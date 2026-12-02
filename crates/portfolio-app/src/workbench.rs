//! Data for the local workbench (#1048): the agent queries run once under one grant and gathered
//! into a static bundle. The page ranks and decides nothing; every row is an `agent_query` or
//! `registry_query` answer, so the workbench is a view over the query layer, not a second registry.
use crate::agent_query::{self as aq, Defaults, Query, WireRequest};
use crate::registry::{DecisionAuthority, RegistryAccess, RegistryModel};
use crate::registry_query as rq;
use portfolio_domain::registry::EntityKind;
use portfolio_domain::Result;
use serde_json::{json, Value as Json};

pub const SCHEMA: &str = "portfolio-workbench-v1";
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
    Ok(out)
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
