//! `portfolio-agent-query-v2` (v1 from #1046, owner direction 2026-11-30; v2 adds
//! `get_activity_candidates`, D89): the agent queries over one
//! current-grant-filtered registry view. Additive; `registry-query-v1` and `capability-query-v1`
//! are untouched. Every call rechecks the grant, so a cached model never widens access.
//!
//! Nothing here infers equivalence, picks a canonical implementation, ranks by an invented score
//! or assigns work. Similarity and duplicate rows are labelled candidates; next actions are the
//! gaps the evidence itself declares. A hidden project, a denied one and a missing one all give
//! the same empty answer.
use crate::activity_derive::{DerivedDocument, Flag, LinkCandidate, DERIVED_CONTRACT};
use crate::publication::repository_entity_id;
use crate::registry::{
    ClaimView, ConflictState, DecisionAuthority, RegistryAccess, RegistryModel, RegistryView,
    Selection,
};
use crate::registry_query::hash;
use portfolio_domain::registry::ActivityKind;
use portfolio_domain::registry::{Applicability, EntityKind, Instant, Predicate};
use portfolio_domain::taxonomy::{index, CapabilityEntry};
use portfolio_domain::{Result, Status};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as Json};
use std::collections::{BTreeMap, BTreeSet};

pub const CONTRACT: &str = "portfolio-agent-query-v2";
const SCHEMA_VERSION: u32 = 2;
const MAX_LIMIT: usize = 100;
/// The one diagnostic for any unusable cursor: forged, stale or for another request alike.
pub const INVALID_CURSOR: &str = "invalid or changed query cursor";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireRequest {
    pub contract: String,
    pub knowledge: String,
    pub effective: String,
    /// Evidence retrieved before this instant is labelled stale.
    pub stale_before: String,
    /// Rows per page, 1..=100.
    pub limit: usize,
    /// The previous response's `next_cursor`, unchanged. Opaque.
    pub cursor: Option<String>,
    pub query: Query,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Query {
    /// List every query with its availability and limits.
    Describe,
    FindExistingCapability {
        capability: Option<String>,
    },
    FindSimilarProjects {
        project: String,
    },
    GetProjectContext {
        project: String,
    },
    IdentifyDuplicates,
    RecommendConsolidation,
    GetPortfolioPriorities,
    ExplainProjectRelationships {
        project: String,
    },
    RecommendNextAction {
        project: String,
    },
    /// Advisory activity observations, link candidates and dormancy candidates from a derived
    /// document supplied to the call; all visible ones, or those touching `project`.
    GetActivityCandidates {
        project: Option<String>,
    },
}

#[derive(Debug, Serialize)]
pub struct Response {
    pub contract: &'static str,
    pub schema_version: u32,
    /// SHA-256 of the complete visible answer, independent of paging and of hidden data.
    pub snapshot: String,
    pub availability: &'static str,
    /// The registry has a whole-registry gap: valid but partial, never complete or current.
    pub partial: bool,
    pub items: Vec<Json>,
    pub next_cursor: Option<String>,
}

/// Every query and what it can and cannot answer. Unsupported means unsupported, never empty.
pub fn describe() -> Vec<Json> {
    let q = |name: &str, limits: &str| json!({"query": name, "available": true, "limits": limits});
    vec![
        q("find_existing_capability", "documented capability labels and claimed provisions; no equivalence is inferred"),
        q("find_similar_projects", "shared capability contract ids or exact labels; a lexical hint, not equivalence, and no score"),
        q("get_project_context", "visible repositories, provisions, relationships and declared gaps; activity and blockers appear only when claimed"),
        q("identify_duplicates", "candidates sharing a label across repositories; verified_duplicate is always false"),
        q("recommend_consolidation", "advisory candidates with tradeoffs; consolidation needs an owner decision and is never executed"),
        q("get_portfolio_priorities", "owner-claimed objectives and who pursues them; empty until objective claims exist; no invented ranking"),
        q("explain_project_relationships", "one-hop claims touching the project and its repositories, with evidence"),
        q("recommend_next_action", "gaps, conflicts, planned work and stale evidence the registry declares; no task assignment"),
        q("get_activity_candidates", "advisory candidates from a derived development document supplied to the call, filtered to visible entities; empty `missing_or_unavailable` without one; observed inactivity is not abandonment and nothing is decided"),
    ]
}

struct Ctx<'a> {
    view: RegistryView<'a>,
    stale: Instant,
    activity: Option<&'a DerivedDocument>,
}
impl<'a> Ctx<'a> {
    fn live(&self) -> impl Iterator<Item = &ClaimView<'a>> {
        self.view.claims.iter().filter(|v| {
            v.applicability != Applicability::Outside && v.selection != Selection::Superseded
        })
    }
    fn is_stale(&self, ids: &[String]) -> bool {
        ids.iter().any(|id| {
            self.view
                .evidence
                .iter()
                .find(|e| &e.id == id)
                .is_none_or(|e| Instant::parse(&e.retrieved_at).map_or(true, |t| t < self.stale))
        })
    }
    fn kind(&self, id: &str) -> Option<EntityKind> {
        self.view
            .entities
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.kind)
    }
    /// A project is a Project or Repository entity; its repositories are itself or `uses_repository`.
    fn repos(&self, id: &str) -> Option<Vec<&'a str>> {
        match self.kind(id)? {
            EntityKind::Repository => self
                .view
                .entities
                .iter()
                .find(|e| e.id == id)
                .map(|e| vec![e.id.as_str()]),
            EntityKind::Project => {
                let mut r: Vec<&str> = self
                    .live()
                    .filter(|v| {
                        v.claim.subject == id && v.claim.predicate == Predicate::UsesRepository
                    })
                    .filter_map(|v| v.claim.value.entity())
                    .filter(|t| self.kind(t) == Some(EntityKind::Repository))
                    .collect();
                r.sort_unstable();
                r.dedup();
                Some(r)
            }
            _ => None,
        }
    }
}

fn status(s: Status) -> &'static str {
    match s {
        Status::Observed => "observed",
        Status::Planned => "planned",
    }
}
fn applicability_name(a: Applicability) -> &'static str {
    match a {
        Applicability::Certain => "certain",
        Applicability::Uncertain => "uncertain",
        Applicability::Outside => "outside",
    }
}
fn selection_name(s: Selection) -> &'static str {
    match s {
        Selection::Candidate => "candidate",
        Selection::Superseded => "superseded",
        Selection::PossiblySuperseded => "possibly_superseded",
    }
}
/// A conflict is worth a next action only while unresolved and not itself superseded by a later
/// recognition (a verified resolution keeps the original record as superseded history).
pub fn is_open(state: ConflictState, selection: Selection) -> bool {
    state == ConflictState::Unresolved && selection != Selection::Superseded
}
fn provision_rows(c: &Ctx, e: &CapabilityEntry) -> Vec<Json> {
    e.provisions
        .iter()
        .map(|p| {
            json!({"implementation_id": p.implementation.id, "implementation_label": p.implementation.label,
                "repositories": p.repositories, "status": status(p.status), "basis": p.basis,
                "claim_id": p.claim_id, "evidence_ids": p.evidence_ids, "stale": c.is_stale(p.evidence_ids),
                "applicability": c.view.claims.iter().find(|v| v.claim.id == p.claim_id).map(|v| applicability_name(v.applicability)),
                "selection": c.view.claims.iter().find(|v| v.claim.id == p.claim_id).map(|v| selection_name(v.selection))})
        })
        .collect()
}
/// repository id -> (capability id, label) for every claimed provision.
fn repo_capabilities<'a>(
    caps: &[CapabilityEntry<'a>],
) -> BTreeMap<&'a str, BTreeSet<(&'a str, &'a str)>> {
    let mut out: BTreeMap<&str, BTreeSet<(&str, &str)>> = BTreeMap::new();
    for e in caps {
        for p in &e.provisions {
            for r in &p.repositories {
                out.entry(r)
                    .or_default()
                    .insert((e.capability.id.as_str(), e.capability.label.as_str()));
            }
        }
    }
    out
}
fn edge(c: &Ctx, v: &ClaimView) -> Json {
    json!({"claim_id": v.claim.id, "subject": v.claim.subject, "predicate": v.claim.predicate,
        "object": v.claim.value.entity(), "basis": v.claim.basis, "status": status(v.claim.content_status),
        "applicability": format!("{:?}", v.applicability).to_lowercase(), "selection": selection_name(v.selection),
        "evidence_ids": v.claim.evidence_ids, "stale": c.is_stale(&v.claim.evidence_ids)})
}
/// A project's own non-relationship claims (lifecycle, maturity, activity, ownership) with the
/// same applicability, selection and provenance fields as relationships.
fn state_claim(c: &Ctx, v: &ClaimView) -> Json {
    json!({"claim_id": v.claim.id, "predicate": v.claim.predicate, "value": v.claim.value, "basis": v.claim.basis,
        "status": status(v.claim.content_status), "applicability": applicability_name(v.applicability),
        "selection": selection_name(v.selection), "valid_from": v.claim.valid_from, "valid_until": v.claim.valid_until,
        "evidence_ids": v.claim.evidence_ids, "stale": c.is_stale(&v.claim.evidence_ids)})
}
type Rows = Vec<(String, Json)>;

/// Duplicate candidates: capabilities sharing an exact label across at least two repositories.
fn duplicate_rows(c: &Ctx, caps: &[CapabilityEntry]) -> Rows {
    let mut by_label: BTreeMap<&str, Vec<&CapabilityEntry>> = BTreeMap::new();
    for e in caps.iter().filter(|e| !e.provisions.is_empty()) {
        by_label.entry(&e.capability.label).or_default().push(e);
    }
    by_label
        .into_iter()
        .filter_map(|(label, entries)| {
            let repos: BTreeSet<&str> = entries.iter().flat_map(|e| &e.provisions).flat_map(|p| p.repositories.iter().copied()).collect();
            let impls: BTreeSet<&str> = entries.iter().flat_map(|e| &e.provisions).map(|p| p.implementation.id.as_str()).collect();
            (repos.len() >= 2 || impls.len() >= 2).then(|| {
                let planned = entries.iter().flat_map(|e| &e.provisions).any(|p| p.status == Status::Planned);
                let provisions: Vec<Json> = entries.iter().flat_map(|e| provision_rows(c, e)).collect();
                (label.to_string(), json!({"label": label, "capability_ids": entries.iter().map(|e| &e.capability.id).collect::<Vec<_>>(),
                    "repositories": repos, "provisions": provisions, "verified_duplicate": false,
                    "note": if planned { "At least one provision is only planned; a shared label does not establish equivalent behaviour." }
                            else { "Provisions share a documented label; behaviour has not been compared." }}))
            })
        })
        .collect()
}

/// Candidates from the supplied derived document, each only if every entity it names is visible
/// under the current grant. Hidden, denied, missing and unsupplied all give the same empty answer.
fn activity_rows(c: &Ctx, project: &Option<String>) -> Result<(Rows, &'static str)> {
    const NONE: (Rows, &str) = (Vec::new(), "missing_or_unavailable");
    let Some(doc) = c.activity else {
        return Ok(NONE);
    };
    if doc.contract != DERIVED_CONTRACT || doc.schema_version != 1 || !doc.advisory {
        return Err("unsupported derived activity document".into());
    }
    let mine = match project {
        Some(p) => match c.repos(p) {
            Some(r) => Some(r),
            None => return Ok(NONE),
        },
        None => None,
    };
    let visible = |id: &str| matches!(c.kind(id), Some(EntityKind::Repository));
    let wanted = |repo: &str, project_id: Option<&str>| {
        visible(repo)
            && mine.as_ref().is_none_or(|m| {
                m.contains(&repo) || project_id.is_some_and(|p| project.as_deref() == Some(p))
            })
    };
    // Evidence names only the visible entities a row concerns. Whole-source provenance (the
    // snapshot digest, its completeness) can differ solely because a hidden repository is in the
    // source, so it stays internal; completeness is scoped to the visible view instead.
    let evidence = |repo: &str, extra: Option<&str>| -> Vec<String> {
        let mut e = vec![repo.to_string()];
        e.extend(extra.map(String::from));
        e
    };
    let complete_here = doc
        .unavailable
        .iter()
        .all(|id| !visible(&repository_entity_id(*id)));
    let mut rows: Rows = Vec::new();
    let mut push = |kind: &str, key: String, basis: &str, detail: Json| {
        rows.push((
            format!("{kind}:{key}"),
            json!({"kind": kind, "basis": basis, "advisory": true, "decision_required": true,
                "snapshot_generated_at": doc.snapshot_generated_at, "snapshot_complete": complete_here, "detail": detail}),
        ))
    };
    for o in &doc.derived.observations {
        let repo = repository_entity_id(o.repo_id);
        if wanted(&repo, None) {
            push(
                "activity_observation",
                repo.clone(),
                "observed",
                json!({"repository": repo, "activity_kind": o.kind,
                "occurred_at": o.occurred_at, "description": o.description, "complete": o.complete, "flags": o.flags,
                "evidence": evidence(&repo, None)}),
            );
        }
    }
    // Ambiguity flags count matches across the whole source, so a hidden repository or project
    // could change them. Only per-repository flags are kept; the aggregate ones are recomputed
    // from the links the caller is authorized to see, before any project scoping.
    let authorized: Vec<&LinkCandidate> = doc
        .derived
        .links
        .iter()
        .filter(|l| visible(&repository_entity_id(l.repo_id)) && c.kind(&l.project_id).is_some())
        .collect();
    for l in &authorized {
        let repo = repository_entity_id(l.repo_id);
        if !wanted(&repo, Some(&l.project_id)) {
            continue;
        }
        let projects = authorized.iter().filter(|o| o.repo_id == l.repo_id).count();
        let repos = authorized
            .iter()
            .filter(|o| o.project_id == l.project_id)
            .count();
        let mut flags: Vec<Flag> = l
            .flags
            .iter()
            .copied()
            .filter(|f| matches!(f, Flag::Archived | Flag::Fork))
            .collect();
        flags.extend((projects > 1).then_some(Flag::SharedRepository));
        flags.extend((repos > 1).then_some(Flag::MultipleRepositories));
        flags.sort();
        push(
            "link_candidate",
            l.id.clone(),
            "inferred",
            json!({"repository": repo, "project": l.project_id,
            "label": l.label, "flags": flags, "verified": false,
            "note": "A name match only; nothing is linked or written to the registry.",
            "evidence": evidence(&repo, Some(&l.project_id))}),
        );
    }
    for d in &doc.derived.dormancy {
        let repo = repository_entity_id(d.repo_id);
        // Only a complete observation of real work can be dormant; Unknown and Metadata never are.
        let real = doc.derived.observations.iter().any(|o| {
            o.repo_id == d.repo_id && o.kind == ActivityKind::MeaningfulWork && o.complete
        });
        if real && wanted(&repo, None) {
            push(
                "dormancy_candidate",
                repo.clone(),
                "observed",
                json!({"repository": repo, "last_work_at": d.last_work_at,
                "idle_days": d.idle_days, "window_days": d.window_days, "flags": d.flags,
                "note": "Observed inactivity for the window, not abandonment; the owner decides lifecycle.",
                "evidence": evidence(&repo, None)}),
            );
        }
    }
    Ok((rows, "available_or_unknown"))
}

fn build(c: &Ctx, q: &Query) -> Result<(Rows, &'static str)> {
    let caps = index(c.view.entities.iter().copied(), c.live().map(|v| v.claim));
    let mut rows: Rows = Vec::new();
    let mut avail = "available_or_unknown";
    match q {
        Query::Describe => {
            rows = describe().into_iter().map(|j| (j["query"].as_str().unwrap_or_default().to_string(), j)).collect()
        }
        Query::FindExistingCapability { capability } => {
            for e in caps.iter().filter(|e| capability.as_deref().is_none_or(|id| e.capability.id == id)) {
                rows.push((e.capability.id.clone(), json!({"id": e.capability.id, "label": e.capability.label, "provisions": provision_rows(c, e)})));
            }
        }
        Query::GetActivityCandidates { project } => return activity_rows(c, project).map(|(mut r, a)| { r.sort_by(|x, y| x.0.cmp(&y.0)); (r, a) }),
        Query::IdentifyDuplicates => rows = duplicate_rows(c, &caps),
        Query::RecommendConsolidation => {
            rows = duplicate_rows(c, &caps)
                .into_iter()
                .map(|(k, mut j)| {
                    j["decision_required"] = json!(true);
                    j["tradeoffs"] = json!("Sharing code can reduce drift but adds adapter and version coordination; keep domain-specific interpretation.");
                    j["possible_loss"] = json!("Consolidation could lose behaviour that has not been verified equivalent.");
                    j["advisory_only"] = json!(true);
                    (k, j)
                })
                .collect()
        }
        Query::GetPortfolioPriorities => {
            for o in c.view.entities.iter().filter(|e| e.kind == EntityKind::Objective) {
                let pursuers: Vec<Json> = c.live().filter(|v| v.claim.predicate == Predicate::Pursues && v.claim.value.entity() == Some(o.id.as_str())).map(|v| edge(c, v)).collect();
                rows.push((o.id.clone(), json!({"objective": o, "pursued_by": pursuers})));
            }
        }
        Query::FindSimilarProjects { project }
        | Query::GetProjectContext { project }
        | Query::ExplainProjectRelationships { project }
        | Query::RecommendNextAction { project } => {
            let Some(mine) = c.repos(project) else { return Ok((rows, "missing_or_unavailable")) };
            let by_repo = repo_capabilities(&caps);
            let owned = |repos: &[&str]| -> BTreeSet<(&str, &str)> { repos.iter().filter_map(|r| by_repo.get(r)).flatten().copied().collect() };
            let own = owned(&mine);
            avail = "available_or_unknown";
            match q {
                Query::FindSimilarProjects { .. } => {
                    for other in c.view.entities.iter().filter(|e| matches!(e.kind, EntityKind::Project | EntityKind::Repository) && &e.id != project && !mine.contains(&e.id.as_str())) {
                        let theirs = owned(&c.repos(&other.id).unwrap_or_default());
                        let ids: Vec<&str> = own.iter().filter(|a| theirs.iter().any(|b| a.0 == b.0)).map(|a| a.0).collect();
                        let labels: Vec<&str> = own.iter().filter(|a| !ids.contains(&a.0) && theirs.iter().any(|b| a.1 == b.1)).map(|a| a.1).collect();
                        if ids.is_empty() && labels.is_empty() { continue }
                        rows.push((other.id.clone(), json!({"project": other, "shared_contract_ids": ids, "shared_labels": labels,
                            "note": "Shared contract ids are analyzer assertions; shared labels are lexical only. Neither shows equivalent behaviour."})));
                    }
                }
                Query::GetProjectContext { .. } => {
                    let provisions: Vec<Json> = caps.iter().flat_map(|e| provision_rows(c, e).into_iter().zip(&e.provisions).filter(|(_, p)| p.repositories.iter().any(|r| mine.contains(r))).map(|(j, _)| json!({"capability_id": e.capability.id, "capability_label": e.capability.label, "provision": j})).collect::<Vec<_>>()).collect();
                    let edges: Vec<Json> = c.live().filter(|v| v.claim.value.entity().is_some() && (v.claim.subject == *project || v.claim.value.entity() == Some(project))).map(|v| edge(c, v)).collect();
                    let state: Vec<Json> = c.live().filter(|v| v.claim.subject == *project && v.claim.value.entity().is_none()).map(|v| state_claim(c, v)).collect();
                    let missing: Vec<_> = c.view.missing.iter().filter(|m| m.subject.as_deref() == Some(project)).collect();
                    rows.push((project.clone(), json!({"project": c.view.entities.iter().find(|e| &e.id == project), "repositories": mine,
                        "provisions": provisions, "relationships": edges, "state": state, "missing": missing})));
                }
                Query::ExplainProjectRelationships { .. } => {
                    let touched: BTreeSet<&str> = mine.iter().copied().chain([project.as_str()]).collect();
                    for v in c.live().filter(|v| v.claim.value.entity().is_some_and(|t| touched.contains(t) || touched.contains(v.claim.subject.as_str()))) {
                        rows.push((v.claim.id.clone(), edge(c, v)));
                    }
                }
                _ => {
                    let mut push = |kind: &str, key: String, detail: Json| rows.push((format!("{kind}:{key}"), json!({"key": format!("{kind}:{key}"), "kind": kind, "detail": detail, "advisory_only": true})));
                    for m in c.view.missing.iter().filter(|m| m.subject.as_deref() == Some(project)) {
                        push("fill_gap", m.dimension.clone(), json!(m));
                    }
                    let has = |p: Predicate| c.live().any(|v| v.claim.subject == *project && v.claim.predicate == p);
                    for (p, name) in [(Predicate::Lifecycle, "lifecycle"), (Predicate::Maturity, "maturity"), (Predicate::Activity, "activity")] {
                        if !has(p) { push("fill_gap", format!("undeclared:{name}"), json!({"dimension": name, "reason": "no claim recorded"})) }
                    }
                    for e in &caps {
                        for (j, p) in provision_rows(c, e).into_iter().zip(&e.provisions).filter(|(_, p)| p.repositories.iter().any(|r| mine.contains(r))) {
                            if p.status == Status::Planned { push("verify_planned", p.claim_id.to_string(), j.clone()) }
                            if j["stale"] == json!(true) { push("refresh_stale", p.claim_id.to_string(), j) }
                        }
                    }
                    for k in c.view.conflicts.iter().filter(|k| is_open(k.state, k.selection)) {
                        let mine_claim = k.conflict.claim_ids.iter().any(|id| c.view.claims.iter().any(|v| &v.claim.id == id && (v.claim.subject == *project || mine.contains(&v.claim.subject.as_str()))));
                        if mine_claim { push("resolve_conflict", k.conflict.id.clone(), json!(k.conflict)) }
                    }
                }
            }
        }
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    Ok((rows, avail))
}

pub fn query(
    model: &RegistryModel,
    request: &WireRequest,
    access: &impl RegistryAccess,
    authority: &impl DecisionAuthority,
) -> Result<Response> {
    query_with(model, request, access, authority, None)
}

/// `query` with an optional derived development document for `get_activity_candidates`. The
/// caller has already verified the document's source binding against the current configuration.
pub fn query_with(
    model: &RegistryModel,
    request: &WireRequest,
    access: &impl RegistryAccess,
    authority: &impl DecisionAuthority,
    activity: Option<&DerivedDocument>,
) -> Result<Response> {
    if request.contract != CONTRACT || !(1..=MAX_LIMIT).contains(&request.limit) {
        return Err("unsupported query contract or page limit".into());
    }
    let ctx = Ctx {
        stale: Instant::parse(&request.stale_before)?,
        view: model.view(&request.knowledge, &request.effective, access, authority)?,
        activity,
    };
    let (rows, availability) = build(&ctx, &request.query)?;
    let mut missing: Vec<_> = ctx
        .view
        .missing
        .iter()
        .chain(&ctx.view.registry_missing)
        .collect();
    missing.sort_by(|a, b| (&a.subject, &a.dimension).cmp(&(&b.subject, &b.dimension)));
    let snapshot = hash(&(&rows, &missing, availability))?;
    let mut bound = request.clone();
    bound.cursor = None;
    let binding = hash(&(snapshot.as_str(), bound))?;
    let offset = match &request.cursor {
        None => 0,
        Some(cursor) => {
            let (token, n) = cursor.split_once(':').ok_or(INVALID_CURSOR)?;
            let n: usize = n.parse().map_err(|_| INVALID_CURSOR)?;
            if token != binding || n == 0 || n >= rows.len() || !n.is_multiple_of(request.limit) {
                return Err(INVALID_CURSOR.into());
            }
            n
        }
    };
    let next = offset + request.limit;
    Ok(Response {
        contract: CONTRACT,
        schema_version: SCHEMA_VERSION,
        partial: !ctx.view.registry_missing.is_empty(),
        availability,
        items: rows
            .iter()
            .skip(offset)
            .take(request.limit)
            .map(|r| r.1.clone())
            .collect(),
        next_cursor: (next < rows.len()).then(|| format!("{binding}:{next}")),
        snapshot,
    })
}

/// Per-server defaults a tool call may override. Explicit, so a run is reproducible.
#[derive(Clone, Debug)]
pub struct Defaults {
    pub knowledge: String,
    pub effective: String,
    pub stale_before: String,
}

const NAMES: [&str; 9] = [
    "find_existing_capability",
    "find_similar_projects",
    "get_project_context",
    "identify_duplicates",
    "recommend_consolidation",
    "get_portfolio_priorities",
    "explain_project_relationships",
    "recommend_next_action",
    "get_activity_candidates",
];

/// Read-only tool definitions (name, description, JSON input schema) for a protocol adapter.
pub fn tool_specs() -> Vec<Json> {
    let text = |d: &str| json!({"type": "string", "description": d});
    describe()
        .into_iter()
        .zip(NAMES)
        .map(|(d, name)| {
            let mut props = json!({
                "limit": {"type": "integer", "minimum": 1, "maximum": MAX_LIMIT},
                "cursor": text("next_cursor from the previous page, unchanged"),
                "knowledge": text("RFC 3339 knowledge time; server default if omitted"),
                "effective": text("RFC 3339 effective time; server default if omitted"),
                "stale_before": text("evidence retrieved earlier is labelled stale"),
            });
            let mut required: Vec<&str> = Vec::new();
            if name == "get_activity_candidates" {
                props["project"] = text("Project or repository entity id; all visible candidates if omitted");
            } else if !matches!(
                name,
                "find_existing_capability" | "identify_duplicates" | "recommend_consolidation" | "get_portfolio_priorities"
            ) {
                props["project"] = text("Project or repository entity id");
                required.push("project");
            }
            if name == "find_existing_capability" {
                props["capability"] = text("One capability id; all visible ones if omitted");
            }
            json!({"name": name, "description": d["limits"],
                "inputSchema": {"type": "object", "properties": props, "required": required, "additionalProperties": false}})
        })
        .collect()
}

/// Map one tool call to a request. Unknown tools, unknown arguments and bad types are refused.
pub fn tool_request(name: &str, args: &Json, d: &Defaults) -> Result<WireRequest> {
    let spec = tool_specs()
        .into_iter()
        .find(|s| s["name"] == name)
        .ok_or_else(|| format!("unknown tool: {name}"))?;
    let obj = args.as_object().ok_or("arguments must be an object")?;
    if let Some(k) = obj
        .keys()
        .find(|k| spec["inputSchema"]["properties"].get(k.as_str()).is_none())
    {
        return Err(format!("unknown argument: {k}").into());
    }
    let get = |k: &str| -> Result<Option<String>> {
        match obj.get(k) {
            None | Some(Json::Null) => Ok(None),
            Some(Json::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(format!("argument {k} must be a string").into()),
        }
    };
    let need = |k: &str| -> Result<String> {
        get(k)?.ok_or_else(|| format!("missing argument: {k}").into())
    };
    let limit = match obj.get("limit") {
        None | Some(Json::Null) => 50,
        Some(v) => v.as_u64().ok_or("limit must be an integer")? as usize,
    };
    let query = match name {
        "find_existing_capability" => Query::FindExistingCapability {
            capability: get("capability")?,
        },
        "find_similar_projects" => Query::FindSimilarProjects {
            project: need("project")?,
        },
        "get_project_context" => Query::GetProjectContext {
            project: need("project")?,
        },
        "identify_duplicates" => Query::IdentifyDuplicates,
        "recommend_consolidation" => Query::RecommendConsolidation,
        "get_portfolio_priorities" => Query::GetPortfolioPriorities,
        "explain_project_relationships" => Query::ExplainProjectRelationships {
            project: need("project")?,
        },
        "get_activity_candidates" => Query::GetActivityCandidates {
            project: get("project")?,
        },
        _ => Query::RecommendNextAction {
            project: need("project")?,
        },
    };
    Ok(WireRequest {
        contract: CONTRACT.into(),
        knowledge: get("knowledge")?.unwrap_or_else(|| d.knowledge.clone()),
        effective: get("effective")?.unwrap_or_else(|| d.effective.clone()),
        stale_before: get("stale_before")?.unwrap_or_else(|| d.stale_before.clone()),
        limit,
        cursor: get("cursor")?,
        query,
    })
}
