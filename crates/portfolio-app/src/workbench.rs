//! Data for the local workbench (#1048): the agent queries run once under one grant and gathered
//! into a static bundle. The page ranks and decides nothing; every row is an `agent_query` or
//! `registry_query` answer, so the workbench is a view over the query layer, not a second registry.
use crate::agent_query::{self as aq, Defaults, Query, WireRequest};
use crate::registry::{DecisionAuthority, RegistryAccess, RegistryModel};
use crate::registry_query as rq;
use portfolio_domain::registry::EntityKind;
use portfolio_domain::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as Json};

/// How complete a source was when the snapshot was made.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceState {
    Complete,
    Partial,
}

/// One row of the freshness table: where data came from, when it was observed and what is missing.
/// A source the operator did not provide has no row; the page says "not provided" itself.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct SourceStatus {
    pub id: String,
    pub label: String,
    pub kind: String,
    /// The source's own observation time, never the time the snapshot was made.
    pub observed_at: String,
    pub state: SourceState,
    pub gaps: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    contract: String,
    sources: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    label: String,
    kind: String,
    path: String,
}

/// Read the operator manifest. `read` loads a source file by its manifest path; the caller owns I/O.
/// Unknown contracts, kinds, fields and duplicate ids are refused, never skipped (D21). U1 reads
/// freshness only: the derived file's binding is checked where its data is shown (D93).
pub fn sources_from_manifest(
    manifest: &[u8],
    read: &dyn Fn(&str) -> Result<Vec<u8>>,
) -> Result<Vec<SourceStatus>> {
    let m: Manifest = serde_json::from_slice(manifest)?;
    if m.contract != SOURCES_CONTRACT {
        return Err(format!("sources manifest must declare contract {SOURCES_CONTRACT}").into());
    }
    if m.sources.len() > MAX_SOURCES {
        return Err(format!("sources manifest holds more than {MAX_SOURCES} sources").into());
    }
    let mut out: Vec<SourceStatus> = Vec::new();
    for e in m.sources {
        if e.id == "registry" || out.iter().any(|s| s.id == e.id) {
            return Err(format!("sources manifest repeats the id {:?}", e.id).into());
        }
        let status = match e.kind.as_str() {
            "derived" => derived_status(&e, &read(&e.path)?)?,
            other => return Err(format!("unknown source kind {other:?} for {:?}", e.id).into()),
        };
        out.push(status);
    }
    Ok(out)
}

fn derived_status(e: &Entry, bytes: &[u8]) -> Result<SourceStatus> {
    let d: crate::activity_derive::DerivedDocument = serde_json::from_slice(bytes)
        .map_err(|err| format!("source {:?} is not a derived document: {err}", e.id))?;
    if d.contract != crate::activity_derive::DERIVED_CONTRACT {
        return Err(format!("source {:?} has an unknown derived contract", e.id).into());
    }
    let mut gaps = Vec::new();
    if !d.complete {
        gaps.push("the source run stopped early".to_string());
    }
    if !d.unavailable.is_empty() {
        gaps.push(format!(
            "{} repositories were not observed",
            d.unavailable.len()
        ));
    }
    Ok(SourceStatus {
        id: e.id.clone(),
        label: e.label.clone(),
        kind: e.kind.clone(),
        observed_at: d.snapshot_generated_at,
        state: if gaps.is_empty() {
            SourceState::Complete
        } else {
            SourceState::Partial
        },
        gaps,
    })
}

pub const SCHEMA: &str = "portfolio-workbench-v2";
/// Contract of the operator manifest that names extra sources read at snapshot time (D107).
pub const SOURCES_CONTRACT: &str = "portfolio-workbench-sources-v1";
/// Upper bound on manifest entries, so a bundle stays bounded.
const MAX_SOURCES: usize = 32;
const PAGE: usize = 100;
/// Upper bound on pages followed per query, so a bundle is always bounded.
const MAX_PAGES: usize = 20;

fn all(
    model: &RegistryModel,
    d: &Defaults,
    q: Query,
    access: &impl RegistryAccess,
    auth: &impl DecisionAuthority,
) -> Result<(Vec<Json>, bool, bool)> {
    let (mut items, mut cursor, mut partial, mut cut) = (Vec::new(), None, false, false);
    for page in 0..=MAX_PAGES {
        let r = aq::query(
            model,
            &WireRequest {
                contract: aq::CONTRACT.into(),
                knowledge: d.knowledge.clone(),
                effective: d.effective.clone(),
                stale_before: d.stale_before.clone(),
                limit: PAGE,
                cursor: cursor.take(),
                query: q.clone(),
            },
            access,
            auth,
        )?;
        partial |= r.partial;
        items.extend(r.items);
        match r.next_cursor {
            Some(c) if page < MAX_PAGES => cursor = Some(c),
            Some(_) => cut = true,
            None => break,
        }
    }
    Ok((items, partial, cut))
}

/// Build the bundle under the caller's current grant. `scope` labels every view with the grant it
/// was built under (record count only, never ids), so the scope persists across views.
pub fn bundle(
    model: &RegistryModel,
    d: &Defaults,
    scope_sources: usize,
    extra_sources: &[SourceStatus],
    access: &impl RegistryAccess,
    auth: &impl DecisionAuthority,
) -> Result<Json> {
    let flags = std::cell::Cell::new((false, false));
    let run = |q: Query| -> Result<Vec<Json>> {
        let (items, p, t) = all(model, d, q, access, auth)?;
        let (a, b) = flags.get();
        flags.set((a | p, b | t));
        Ok(items)
    };
    let mut projects = Vec::new();
    for kind in [EntityKind::Project, EntityKind::Repository] {
        let mut cursor = None;
        loop {
            let page = model.query(
                &rq::Request {
                    contract: rq::CONTRACT.into(),
                    knowledge: d.knowledge.clone(),
                    effective: d.effective.clone(),
                    stale_before: Some(d.stale_before.clone()),
                    limit: PAGE,
                    cursor: cursor.take(),
                    query: rq::Query::Entities { kind: Some(kind) },
                },
                access,
                auth,
            )?;
            projects.extend(page["items"].as_array().cloned().unwrap_or_default());
            match page["next_cursor"].as_str() {
                Some(c) => cursor = Some(c.to_string()),
                None => break,
            }
        }
    }
    let mut details = Vec::new();
    for p in &projects {
        let Some(id) = p["entity"]["id"].as_str() else {
            continue;
        };
        let project = id.to_string();
        details.push(json!({
            "id": id,
            "context": run(Query::GetProjectContext { project: project.clone() })?.into_iter().next(),
            "relationships": run(Query::ExplainProjectRelationships { project: project.clone() })?,
            "similar": run(Query::FindSimilarProjects { project: project.clone() })?,
            "next_actions": run(Query::RecommendNextAction { project })?,
        }));
    }
    let mut out = json!({
        "schema": SCHEMA,
        "scope": {"readable_sources": scope_sources, "knowledge": d.knowledge, "effective": d.effective, "stale_before": d.stale_before},
        "projects": projects.iter().map(|p| p["entity"].clone()).collect::<Vec<_>>(),
        "details": details,
        "capabilities": run(Query::FindExistingCapability { capability: None })?,
        "duplicates": run(Query::IdentifyDuplicates)?,
        "consolidation": run(Query::RecommendConsolidation)?,
        "priorities": run(Query::GetPortfolioPriorities)?,
    });
    let (partial, truncated) = flags.get();
    out["partial"] = json!(partial);
    out["truncated"] = json!(truncated);
    out["sources"] = json!(sources(d, partial, truncated, extra_sources));
    Ok(out)
}

/// The freshness table: the registry first, then the operator's sources in manifest order.
fn sources(
    d: &Defaults,
    partial: bool,
    truncated: bool,
    extra: &[SourceStatus],
) -> Vec<SourceStatus> {
    let mut gaps = Vec::new();
    if partial {
        gaps.push("the registry declares a whole-registry gap".to_string());
    }
    if truncated {
        gaps.push("more rows exist than this snapshot holds".to_string());
    }
    let registry = SourceStatus {
        id: "registry".into(),
        label: "Registry".into(),
        kind: "registry".into(),
        observed_at: d.knowledge.clone(),
        state: if gaps.is_empty() {
            SourceState::Complete
        } else {
            SourceState::Partial
        },
        gaps,
    };
    std::iter::once(registry)
        .chain(extra.iter().cloned())
        .collect()
}

/// Embed `bundle` in the page template. Every `<` is escaped (valid JSON) so evidence text can neither
/// close the script nor open an HTML comment or nested script that would stop it closing.
pub fn render(template: &str, bundle: &Json) -> Result<String> {
    const MARK: &str = "null /*BUNDLE*/";
    if template.matches(MARK).count() != 1 {
        return Err("workbench template must contain the bundle marker exactly once".into());
    }
    let data = serde_json::to_string(bundle)?
        .replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");
    Ok(template.replace(MARK, &data))
}
