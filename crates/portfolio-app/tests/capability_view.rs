use portfolio_app::capability_view::*;
use portfolio_app::publication::{map, repository_entity_id, Input};
use portfolio_app::registry::*;
use portfolio_app::sync::SyncRecord;
use portfolio_domain::content::{extract, Candidate, ContentFile, Gap, GapKind};
use portfolio_domain::registry::*;
use portfolio_domain::Status;
use sha2::{Digest, Sha256};

const T1: &str = "2026-11-10T10:00:00Z";
const T2: &str = "2026-11-11T10:00:00Z";
const NOW: &str = "2026-11-12T10:00:00Z";
const DOC: &str = "## Capabilities\n- `gw`: Routes HTTP requests\n\n## Planned capabilities\n- `sso`: Single sign-on\n";

/// Grant that hides sources by record id fragment (a revoked repository or file).
struct Grant(Vec<&'static str>);
impl RegistryAccess for Grant {
    fn can_read(&self, s: &SourceRef) -> bool {
        !self
            .0
            .iter()
            .any(|h| s.record_id == *h || s.record_id.starts_with(h))
    }
}
fn open() -> Grant {
    Grant(vec![])
}
fn record(id: u64, name: &str, at: &str) -> SyncRecord {
    let raw = format!(
        r#"{{"id":{id},"name":"{name}","owner":{{"login":"o"}},"private":true,"archived":false,"fork":false}}"#
    );
    SyncRecord {
        id,
        content_sha256: format!(
            "{:x}",
            Sha256::digest(
                serde_json::to_vec(&serde_json::from_str::<serde_json::Value>(&raw).unwrap())
                    .unwrap()
            )
        ),
        raw_json: raw,
        response_sha256: "r".into(),
        response_url: "https://api.github.com/x".into(),
        retrieved_at: at.into(),
    }
}
fn cands(id: u64, path: &str, text: &str) -> Vec<Candidate> {
    extract(&ContentFile {
        repository_id: repository_entity_id(id),
        path: path.into(),
        commit: "c1".into(),
        blob_id: format!("blob-{id}"),
        text: text.into(),
    })
    .0
}
fn registry(repos: &[u64], gaps: &[(String, Gap)], retrieved: &str) -> RegistryModel {
    build(repos, gaps, retrieved, true)
}
fn build(repos: &[u64], gaps: &[(String, Gap)], retrieved: &str, complete: bool) -> RegistryModel {
    let records: Vec<_> = repos
        .iter()
        .map(|&i| record(i, &format!("r{i}"), T1))
        .collect();
    let candidates: Vec<_> = repos
        .iter()
        .flat_map(|&i| cands(i, &format!("docs/r{i}.md"), DOC))
        .collect();
    let env = map(
        None,
        &Input {
            registry_id: "reg",
            scope_id: "scope",
            records: &records,
            sync_complete: complete,
            candidates: &candidates,
            gaps,
            retrieved_at: retrieved,
            recorded_at: T2,
        },
    )
    .unwrap()
    .envelope;
    RegistryModel::record_authorized(env, &open(), &NoAuthority).unwrap()
}
fn req<'a>() -> Request<'a> {
    Request {
        knowledge: NOW,
        effective: NOW,
        stale_before: T1,
        capability: None,
        after: None,
        max_capabilities: 50,
        max_provisions: 50,
    }
}
fn view(m: &RegistryModel, access: &Grant) -> CapabilityView {
    capability_view(m, &req(), access, &NoAuthority).unwrap()
}
fn json(v: &CapabilityView) -> String {
    serde_json::to_string(v).unwrap()
}

#[test]
fn labels_status_basis_and_repository_without_inferring_equivalence() {
    let m = registry(&[1, 2], &[], T1);
    let v = view(&m, &open());
    // Same documented names in two repositories stay four separate capabilities.
    assert_eq!(v.capabilities.len(), 4);
    let p = &v.capabilities[0].provisions[0];
    assert_eq!(
        (p.basis, p.applicability, p.selection),
        (Basis::Inferred, "uncertain", "candidate")
    );
    assert_eq!(p.repositories.len(), 1);
    assert!(v
        .capabilities
        .iter()
        .flat_map(|c| &c.provisions)
        .any(|p| p.status == Status::Planned));
    assert!(!v.truncated && v.capabilities.iter().all(|c| !c.provisions_truncated));
    assert_eq!(json(&v), json(&view(&m, &open())), "deterministic");
}

#[test]
fn revocation_equals_a_dataset_where_the_hidden_records_never_existed() {
    let both = registry(&[1, 2], &[], T1);
    let only_one = registry(&[1], &[], T1);
    // Revoke repository 2's sync record and document, after publish and on the same cached model.
    let revoked = Grant(vec!["2", "docs/r2.md"]);
    let before = json(&view(&both, &open()));
    let hidden = json(&view(&both, &revoked));
    assert_eq!(hidden, json(&view(&only_one, &open())));
    assert!(!hidden.contains("repo-gh-2") && !hidden.contains("r2.md"));
    // Between calls: the grant is rechecked, so restoring it restores the data and nothing stuck.
    assert_eq!(json(&view(&both, &open())), before);
    assert_eq!(json(&view(&both, &revoked)), hidden);
}

#[test]
fn denied_and_nonexistent_lookups_are_indistinguishable() {
    let m = registry(&[1, 2], &[], T1);
    let target = view(&m, &open())
        .capabilities
        .into_iter()
        .find(|c| c.provisions.iter().any(|p| p.repositories == ["repo-gh-2"]))
        .unwrap()
        .id;
    let ask = |id: &str, access: &Grant| {
        let mut r = req();
        r.capability = Some(id);
        json(&capability_view(&m, &r, access, &NoAuthority).unwrap())
    };
    let denied = ask(&target, &Grant(vec!["2", "docs/r2.md"]));
    assert_eq!(denied, ask("cap-does-not-exist", &open()));
    assert!(ask(&target, &open()).contains(&target));
}

struct Nothing;
impl RegistryAccess for Nothing {
    fn can_read(&self, _: &SourceRef) -> bool {
        false
    }
}

#[test]
fn no_grant_shows_nothing() {
    let m = registry(&[1], &[], T1);
    let v = capability_view(&m, &req(), &Nothing, &NoAuthority).unwrap();
    assert!(v.capabilities.is_empty() && v.missing.is_empty() && !v.truncated);
}

fn incomplete_inventory(v: &CapabilityView) -> bool {
    v.missing
        .iter()
        .any(|m| m.subject.is_none() && m.dimension == "repository_inventory")
}

#[test]
fn incomplete_sync_is_shown_to_a_caller_who_can_see_something() {
    let partial = build(&[1, 2], &[], T1, false);
    assert!(incomplete_inventory(&view(&partial, &open())));
    // Still shown with one repository revoked, and to a lookup that matches nothing.
    assert!(incomplete_inventory(&view(
        &partial,
        &Grant(vec!["2", "docs/r2.md"])
    )));
    let mut r = req();
    r.capability = Some("cap-does-not-exist");
    let v = capability_view(&partial, &r, &open(), &NoAuthority).unwrap();
    assert!(v.capabilities.is_empty() && incomplete_inventory(&v));
    // A complete sync declares no such gap.
    assert!(!incomplete_inventory(&view(
        &registry(&[1, 2], &[], T1),
        &open()
    )));
}

#[test]
fn incomplete_sync_tells_a_caller_with_no_access_nothing() {
    let partial = build(&[1], &[], T1, false);
    let complete = registry(&[1], &[], T1);
    let ask =
        |m: &RegistryModel| json(&capability_view(m, &req(), &Nothing, &NoAuthority).unwrap());
    assert_eq!(ask(&partial), ask(&complete));
    assert!(!ask(&partial).contains("repository_inventory"));
}

#[test]
fn output_is_bounded_with_explicit_truncation_and_bounds_are_validated() {
    let m = registry(&[1, 2], &[], T1);
    let mut r = req();
    r.max_capabilities = 1;
    let v = capability_view(&m, &r, &open(), &NoAuthority).unwrap();
    assert_eq!((v.capabilities.len(), v.truncated), (1, true));
    for bad in [0, 1001] {
        let mut r = req();
        r.max_provisions = bad;
        assert!(capability_view(&m, &r, &open(), &NoAuthority).is_err());
    }
}

#[test]
fn stale_evidence_and_declared_gaps_are_labelled() {
    let gap = (
        "repo-gh-1".to_string(),
        Gap {
            path: "docs/x.md".into(),
            line: None,
            kind: GapKind::Denied,
        },
    );
    let m = registry(&[1], &[gap], T1);
    let mut r = req();
    r.stale_before = "2026-11-10T11:00:00Z";
    let v = capability_view(&m, &r, &open(), &NoAuthority).unwrap();
    assert!(v
        .capabilities
        .iter()
        .flat_map(|c| &c.provisions)
        .all(|p| p.stale));
    assert!(v.missing.iter().any(|m| m.dimension.contains("Denied")));
    assert!(view(&m, &open())
        .capabilities
        .iter()
        .flat_map(|c| &c.provisions)
        .all(|p| !p.stale));
}

#[test]
fn cursor_pages_through_visible_capabilities_and_rejects_hidden_and_unknown_alike() {
    let m = registry(&[1, 2], &[], T1);
    let all: Vec<String> = view(&m, &open())
        .capabilities
        .into_iter()
        .map(|c| c.id)
        .collect();
    let mut seen = vec![];
    let mut after: Option<String> = None;
    loop {
        let mut r = req();
        r.max_capabilities = 1;
        r.after = after.as_deref();
        let v = capability_view(&m, &r, &open(), &NoAuthority).unwrap();
        seen.extend(v.capabilities.iter().map(|c| c.id.clone()));
        assert_eq!(v.truncated, v.next.is_some());
        match v.next {
            Some(n) => after = Some(n),
            None => break,
        }
    }
    assert_eq!(seen, all);
    // A cursor naming a record the grant hides is the same error as an unknown one.
    let hidden_id = all
        .iter()
        .find(|id| {
            let mut r = req();
            r.capability = Some(id);
            capability_view(&m, &r, &open(), &NoAuthority)
                .unwrap()
                .capabilities[0]
                .provisions
                .iter()
                .any(|p| p.repositories == ["repo-gh-2"])
        })
        .unwrap()
        .clone();
    let ask = |id: &str| {
        let mut r = req();
        r.after = Some(id);
        capability_view(&m, &r, &Grant(vec!["2", "docs/r2.md"]), &NoAuthority)
            .unwrap_err()
            .to_string()
    };
    assert_eq!(ask(&hidden_id), ask("cap-does-not-exist"));
}
