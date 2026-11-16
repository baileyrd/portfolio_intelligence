//! Versioned local queries over the existing authorization-filtered temporal model.
use crate::registry::*;
use portfolio_domain::{registry::*, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as Json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, VecDeque};

pub const CONTRACT: &str = "portfolio-registry-query-v1";
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub contract: String,
    pub knowledge: String,
    pub effective: String,
    pub stale_before: Option<String>,
    pub limit: usize,
    pub cursor: Option<String>,
    pub query: Query,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Query {
    Entities {
        kind: Option<EntityKind>,
    },
    Relationships {
        subject: Option<String>,
        predicate: Option<Predicate>,
    },
    ExternalLinks {
        subject: String,
    },
    Graph {
        root: String,
        predicate: Option<Predicate>,
        direction: Direction,
        max_depth: usize,
        max_nodes: usize,
        max_edges: usize,
    },
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Outgoing,
    Incoming,
    Both,
}
pub(crate) fn hash(v: &impl Serialize) -> Result<String> {
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(v)?)))
}
fn selection(v: Selection) -> &'static str {
    match v {
        Selection::Candidate => "candidate",
        Selection::Superseded => "superseded",
        Selection::PossiblySuperseded => "possibly_superseded",
    }
}
fn applicability(v: Applicability) -> &'static str {
    match v {
        Applicability::Outside => "outside",
        Applicability::Certain => "certain",
        Applicability::Uncertain => "uncertain",
    }
}
fn conflict_state(v: ConflictState) -> &'static str {
    match v {
        ConflictState::Outside => "outside",
        ConflictState::Unresolved => "unresolved",
        ConflictState::Resolved => "resolved",
        ConflictState::Uncertain => "uncertain",
    }
}
fn claim(v: &ClaimView<'_>) -> Json {
    json!({"claim": v.claim, "applicability": applicability(v.applicability), "selection": selection(v.selection)})
}
fn sorted(mut values: Vec<Json>) -> Vec<Json> {
    values.sort_by_cached_key(Json::to_string);
    values
}
fn evidence(e: &Evidence, stale: &Option<Instant>) -> Result<Json> {
    let freshness = match stale {
        Some(t) if Instant::parse(&e.retrieved_at)? < *t => "stale",
        Some(_) => "within_requested_cutoff",
        None => "unknown",
    };
    Ok(json!({"evidence":e,"freshness":freshness,"source_time_known":e.source_time.is_some()}))
}
fn supporting(
    v: &RegistryView<'_>,
    claims: &[&ClaimView<'_>],
    stale: &Option<Instant>,
) -> Result<Json> {
    let ids: BTreeSet<_> = claims
        .iter()
        .flat_map(|c| c.claim.evidence_ids.iter())
        .collect();
    let claim_ids: BTreeSet<_> = claims.iter().map(|c| &c.claim.id).collect();
    let decision_ids: BTreeSet<_> = claims
        .iter()
        .filter_map(|c| c.claim.decision_id.as_ref())
        .collect();
    Ok(json!({
        "claims":sorted(claims.iter().map(|c| claim(c)).collect()),
        "evidence":sorted(v.evidence.iter().filter(|e| ids.contains(&e.id))
            .map(|e| evidence(e,stale)).collect::<Result<Vec<_>>>()?),
        "decisions":sorted(v.decisions.iter().filter(|d| decision_ids.contains(&d.id)).map(|d|json!(d)).collect()),
        "conflicts":sorted(v.conflicts.iter().filter(|c| c.conflict.claim_ids.iter().any(|id|claim_ids.contains(id)))
            .map(|c|json!({"conflict":c.conflict,"state":conflict_state(c.state),"selection":selection(c.selection)})).collect())
    }))
}
impl RegistryModel {
    /// Rechecks current access and exact decision authority on every page, including
    /// cached snapshots. Cursor and totals never encode hidden records or raw hashes.
    pub fn query(
        &self,
        request: &Request,
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<Json> {
        if request.contract != CONTRACT || !(1..=100).contains(&request.limit) {
            return Err("unsupported query contract or page limit".into());
        }
        let stale = request
            .stale_before
            .as_deref()
            .map(Instant::parse)
            .transpose()?;
        let v = self.view(&request.knowledge, &request.effective, access, authority)?;
        // Version the complete visible projection, never hidden counts, IDs or raw digests.
        let visible = json!({"registry":v.registry_id,
            "entities":sorted(v.entities.iter().map(|e|json!(e)).collect()),
            "evidence":sorted(v.evidence.iter().map(|e|json!(e)).collect()),
            "claims":sorted(v.claims.iter().map(claim).collect()),
            "decisions":sorted(v.decisions.iter().map(|d|json!(d)).collect()),
            "conflicts":sorted(v.conflicts.iter().map(|c|json!({"value":c.conflict,"state":conflict_state(c.state),"selection":selection(c.selection)})).collect()),
            "missing":sorted(v.missing.iter().map(|m|json!(m)).collect())});
        let snapshot = hash(&visible)?;
        let mut binding = request.clone();
        binding.cursor = None;
        let binding = hash(&(snapshot.as_str(), binding))?;
        let mut rows: Vec<(String, Json)> = Vec::new();
        let mut truncated = false;
        let mut availability = "available_or_unknown";
        match &request.query {
            Query::Entities { kind } => {
                for e in v
                    .entities
                    .iter()
                    .filter(|e| kind.is_none_or(|k| k == e.kind))
                {
                    let claims: Vec<_> = v
                        .claims
                        .iter()
                        .filter(|c| {
                            c.claim.subject == e.id || c.claim.value.entity() == Some(e.id.as_str())
                        })
                        .collect();
                    rows.push((e.id.clone(), json!({"entity":e,"support":supporting(&v,&claims,&stale)?,
                        "missing":sorted(v.missing.iter().filter(|m|m.subject.as_ref()==Some(&e.id)).map(|m|json!(m)).collect())})));
                }
            }
            Query::Relationships { subject, predicate } => {
                for c in v.claims.iter().filter(|c| {
                    c.claim.value.entity().is_some()
                        && subject.as_ref().is_none_or(|s| s == &c.claim.subject)
                        && predicate.is_none_or(|p| p == c.claim.predicate)
                }) {
                    rows.push((c.claim.id.clone(), supporting(&v, &[c], &stale)?));
                }
                if subject
                    .as_ref()
                    .is_some_and(|s| !v.entities.iter().any(|e| &e.id == s))
                {
                    availability = "missing_or_unavailable";
                }
            }
            Query::ExternalLinks { subject } => {
                let claims: Vec<_> = v
                    .claims
                    .iter()
                    .filter(|c| &c.claim.subject == subject)
                    .collect();
                let ids: BTreeSet<_> = claims
                    .iter()
                    .flat_map(|c| c.claim.evidence_ids.iter())
                    .collect();
                for e in v.evidence.iter().filter(|e| ids.contains(&e.id)) {
                    rows.push((e.id.clone(), evidence(e, &stale)?));
                }
                if !v.entities.iter().any(|e| &e.id == subject) {
                    availability = "missing_or_unavailable";
                }
            }
            Query::Graph {
                root,
                predicate,
                direction,
                max_depth,
                max_nodes,
                max_edges,
            } => {
                if *max_depth > 32
                    || !(1..=1000).contains(max_nodes)
                    || !(1..=2000).contains(max_edges)
                {
                    return Err("invalid traversal bounds".into());
                }
                let edges: Vec<_> = {
                    let mut e: Vec<_> = v
                        .claims
                        .iter()
                        .filter(|c| {
                            c.claim.value.entity().is_some()
                                && c.applicability != Applicability::Outside
                                && c.selection != Selection::Superseded
                                && predicate.is_none_or(|p| p == c.claim.predicate)
                        })
                        .collect();
                    e.sort_by_key(|c| &c.claim.id);
                    e
                };
                let mut nodes = BTreeSet::new();
                let mut selected = BTreeSet::new();
                let mut queue = VecDeque::new();
                if v.entities.iter().any(|e| &e.id == root) {
                    nodes.insert(root.as_str());
                    queue.push_back((root.as_str(), 0));
                } else {
                    availability = "missing_or_unavailable";
                }
                while let Some((node, depth)) = queue.pop_front() {
                    for c in &edges {
                        let target = c.claim.value.entity().ok_or("invalid edge")?;
                        let next = if c.claim.subject == node && *direction != Direction::Incoming {
                            Some(target)
                        } else if target == node && *direction != Direction::Outgoing {
                            Some(c.claim.subject.as_str())
                        } else {
                            None
                        };
                        let Some(next) = next else { continue };
                        if selected.contains(c.claim.id.as_str()) {
                            continue;
                        }
                        if depth == *max_depth
                            || selected.len() == *max_edges
                            || (!nodes.contains(next) && nodes.len() == *max_nodes)
                        {
                            truncated = true;
                            continue;
                        }
                        selected.insert(c.claim.id.as_str());
                        if nodes.insert(next) {
                            queue.push_back((next, depth + 1));
                        }
                    }
                }
                for e in v.entities.iter().filter(|e| nodes.contains(e.id.as_str())) {
                    rows.push((format!("node:{}", e.id), json!({"node":e})));
                }
                for c in edges
                    .iter()
                    .filter(|c| selected.contains(c.claim.id.as_str()))
                {
                    rows.push((
                        format!("edge:{}", c.claim.id),
                        supporting(&v, &[c], &stale)?,
                    ));
                }
            }
        }
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        let offset = if let Some(cursor) = &request.cursor {
            let (token, offset) = cursor
                .split_once(':')
                .ok_or("invalid or changed query cursor")?;
            let n = offset
                .parse::<usize>()
                .map_err(|_| "invalid or changed query cursor")?;
            if token != binding || n == 0 || n >= rows.len() || n % request.limit != 0 {
                return Err("invalid or changed query cursor".into());
            }
            n
        } else {
            0
        };
        let next = offset + request.limit;
        Ok(
            json!({"contract":CONTRACT,"snapshot":snapshot,"knowledge":request.knowledge,"effective":request.effective,
            "availability":availability,"source_coverage":"unknown","unavailable_sources":"not_enumerated",
            "truncated":truncated,"items":rows.iter().skip(offset).take(request.limit).map(|(_,v)|v).collect::<Vec<_>>(),
            "next_cursor":if next<rows.len(){Some(format!("{binding}:{next}"))}else{None}}),
        )
    }
}
