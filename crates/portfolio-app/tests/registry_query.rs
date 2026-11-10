use portfolio_app::{registry::*, registry_query::*};
use portfolio_domain::registry::{self, *};
use serde_json::{json, Value as Json};
const NOW: &str = "2026-11-10T12:00:00Z";
struct Access(bool);
impl RegistryAccess for Access {
    fn can_read(&self, _: &SourceRef) -> bool {
        self.0
    }
}
fn input(name: &str) -> Envelope {
    let v: Json = serde_json::from_str(include_str!(
        "../../../contracts/v1/examples/identity-evidence.json"
    ))
    .unwrap();
    let mut e = v[name].clone();
    e["contract"] = registry::CONTRACT.into();
    e["illustrative"] = false.into();
    serde_json::from_value(e).unwrap()
}
fn request(query: Query) -> Request {
    Request {
        contract: portfolio_app::registry_query::CONTRACT.into(),
        knowledge: NOW.into(),
        effective: NOW.into(),
        stale_before: None,
        limit: 100,
        cursor: None,
        query,
    }
}
fn query(e: Envelope, r: &Request) -> Json {
    RegistryModel::query_snapshot(e)
        .unwrap()
        .query(r, &Access(true), &NoAuthority)
        .unwrap()
}
fn entities() -> Request {
    request(Query::Entities { kind: None })
}
fn graph(root: &str) -> Request {
    request(Query::Graph {
        root: root.into(),
        predicate: None,
        direction: Direction::Both,
        max_depth: 10,
        max_nodes: 100,
        max_edges: 100,
    })
}
#[test]
fn shared_repository_and_repositoryless_projects_and_capabilities() {
    let r = request(Query::Relationships {
        subject: None,
        predicate: Some(Predicate::UsesRepository),
    });
    let out = query(input("shared"), &r);
    assert_eq!(out["items"].as_array().unwrap().len(), 3);
    let r = request(Query::Entities {
        kind: Some(EntityKind::Capability),
    });
    assert_eq!(
        query(input("shared"), &r)["items"][0]["entity"]["id"],
        "cap"
    );
    let r = request(Query::Entities {
        kind: Some(EntityKind::Project),
    });
    let out = query(input("research"), &r);
    assert_eq!(out["items"].as_array().unwrap().len(), 1);
    assert_eq!(out["items"][0]["entity"]["id"], "prj-r");
    let r = request(Query::Relationships {
        subject: Some("prj-r".into()),
        predicate: Some(Predicate::UsesRepository),
    });
    assert_eq!(query(input("research"), &r)["items"], json!([]));
}
#[test]
fn pagination_is_deterministic_and_rejects_request_version_snapshot_or_access_changes() {
    let e = input("shared");
    let model = RegistryModel::query_snapshot(e.clone()).unwrap();
    let mut r = entities();
    r.limit = 2;
    let first = model.query(&r, &Access(true), &NoAuthority).unwrap();
    let mut shuffled = e.clone();
    shuffled.entities.reverse();
    shuffled.claims.reverse();
    assert_eq!(query(shuffled, &r), first);
    r.cursor = first["next_cursor"].as_str().map(str::to_owned);
    let second = model.query(&r, &Access(true), &NoAuthority).unwrap();
    assert_ne!(first["items"], second["items"]);
    assert_eq!(first["snapshot"], second["snapshot"]);
    assert!(model.query(&r, &Access(false), &NoAuthority).is_err());
    let mut changed = e;
    changed.entities[0].label.push_str(" changed");
    assert!(RegistryModel::query_snapshot(changed)
        .unwrap()
        .query(&r, &Access(true), &NoAuthority)
        .is_err());
    r.effective = "2026-11-09T00:00:00Z".into();
    assert!(model.query(&r, &Access(true), &NoAuthority).is_err());
    r.contract = "future".into();
    assert!(model.query(&r, &Access(true), &NoAuthority).is_err());
}
#[test]
fn all_pages_have_no_duplicates_or_omissions_and_cursor_validation_is_bounded() {
    let e = input("shared");
    let model = RegistryModel::query_snapshot(e).unwrap();
    let mut r = entities();
    r.limit = 1;
    let mut ids = Vec::new();
    loop {
        let page = model.query(&r, &Access(true), &NoAuthority).unwrap();
        ids.push(
            page["items"][0]["entity"]["id"]
                .as_str()
                .unwrap()
                .to_string(),
        );
        r.cursor = page["next_cursor"].as_str().map(str::to_owned);
        if r.cursor.is_none() {
            break;
        }
    }
    let mut unique = ids.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(ids, unique);
    assert_eq!(ids.len(), 8);
    for cursor in ["broken", ":18446744073709551615", "token:0", "token:2"] {
        r.cursor = Some(cursor.into());
        assert!(model.query(&r, &Access(true), &NoAuthority).is_err());
    }
    r.cursor = None;
    r.limit = 0;
    assert!(model.query(&r, &Access(true), &NoAuthority).is_err());
}
#[test]
fn cycles_terminate_and_graph_bounds_hold_for_both_directions_and_pages() {
    // Shared project/component/repository creates an undirected cycle. No synthetic
    // hierarchy cycle is admitted by the unchanged domain validator.
    let e = input("shared");
    let out = query(e.clone(), &graph("prj-a"));
    assert!(!out["truncated"].as_bool().unwrap());
    assert!(out["items"].as_array().unwrap().len() < 30);
    for (depth, nodes, edges) in [(0, 1, 1), (1, 2, 1), (2, 3, 2)] {
        let mut r = graph("prj-a");
        if let Query::Graph {
            max_depth,
            max_nodes,
            max_edges,
            ..
        } = &mut r.query
        {
            *max_depth = depth;
            *max_nodes = nodes;
            *max_edges = edges;
        }
        let out = query(e.clone(), &r);
        let items = out["items"].as_array().unwrap();
        assert!(items.iter().filter(|i| i.get("node").is_some()).count() <= nodes);
        assert!(
            items
                .iter()
                .filter(|i| i.get("support").is_some() || i.get("claims").is_some())
                .count()
                <= edges
        );
        assert_eq!(out["truncated"], true);
    }
    let mut r = graph("repo-shared");
    if let Query::Graph {
        direction,
        predicate,
        ..
    } = &mut r.query
    {
        *direction = Direction::Incoming;
        *predicate = Some(Predicate::UsesRepository);
    }
    let out = query(e.clone(), &r);
    assert_eq!(out["items"].as_array().unwrap().len(), 5);
    if let Query::Graph { max_depth, .. } = &mut r.query {
        *max_depth = 33;
    }
    assert!(RegistryModel::query_snapshot(e)
        .unwrap()
        .query(&r, &Access(true), &NoAuthority)
        .is_err());
}
#[test]
fn missing_endpoints_are_rejected_and_missing_queries_are_indistinguishable_from_denied() {
    let mut e = input("shared");
    e.entities.retain(|e| e.id != "repo-shared");
    assert!(RegistryModel::query_snapshot(e).is_err());
    let model = RegistryModel::query_snapshot(input("shared")).unwrap();
    let missing = model
        .query(&graph("absent"), &Access(true), &NoAuthority)
        .unwrap();
    let denied = model
        .query(&graph("repo-shared"), &Access(false), &NoAuthority)
        .unwrap();
    assert_eq!(missing["availability"], denied["availability"]);
    assert_eq!(missing["items"], denied["items"]);
    assert_eq!(denied["next_cursor"], Json::Null);
    assert_eq!(denied["truncated"], false);
    assert!(!denied.to_string().contains("repo-shared"));
}
#[test]
fn stale_unknown_evidence_and_conflicts_preserve_source_identity_and_uncertainty() {
    let mut r = request(Query::ExternalLinks {
        subject: "prj-r".into(),
    });
    r.stale_before = Some(NOW.into());
    let mut e = input("research");
    for ev in &mut e.evidence {
        ev.source_time = None;
    }
    let out = query(e, &r);
    assert_eq!(out["items"][0]["freshness"], "stale");
    assert_eq!(out["items"][0]["source_time_known"], false);
    assert_eq!(
        out["items"][0]["evidence"]["source"]["revision"],
        "synthetic-revision-1"
    );
    let out = query(input("conflict"), &entities());
    let s = out.to_string();
    assert!(s.contains("conflicts"));
    assert!(s.contains("uncertain"));
    let out = query(input("research"), &entities());
    assert!(out.to_string().contains("planned"));
    assert!(out.to_string().contains("inferred"));
}
#[test]
fn denied_private_content_cannot_change_totals_cursors_graph_metadata_or_visible_version() {
    struct Selective;
    impl RegistryAccess for Selective {
        fn can_read(&self, s: &SourceRef) -> bool {
            s.record_id != "secret-record"
        }
    }
    let public = input("research");
    let mut mixed = public.clone();
    let mut ev = mixed.evidence[0].clone();
    ev.id = "secret-evidence".into();
    ev.source.record_id = "secret-record".into();
    mixed.evidence.push(ev);
    mixed.entities.push(Entity {
        id: "secret-project".into(),
        kind: EntityKind::Project,
        label: "secret-label".into(),
    });
    let mut c = mixed.claims[2].clone();
    c.id = "secret-claim".into();
    c.subject = "secret-project".into();
    c.evidence_ids = vec!["secret-evidence".into()];
    mixed.claims.push(c);
    let a = RegistryModel::query_snapshot(public).unwrap();
    let b = RegistryModel::query_snapshot(mixed).unwrap();
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
    assert!(!format!("{b:?}").contains("secret"));
    for r in [
        entities(),
        graph("prj-r"),
        request(Query::ExternalLinks {
            subject: "prj-r".into(),
        }),
    ] {
        assert_eq!(
            a.query(&r, &Selective, &NoAuthority).unwrap(),
            b.query(&r, &Selective, &NoAuthority).unwrap()
        );
    }
}
#[test]
fn query_loading_never_grants_decision_authority_and_knowledge_cutoffs_are_rechecked() {
    let mut e = input("decision");
    for d in &mut e.decisions {
        d.illustrative = false;
    }
    let model = RegistryModel::query_snapshot(e).unwrap();
    let out = model
        .query(&entities(), &Access(true), &NoAuthority)
        .unwrap();
    assert!(!out.to_string().contains("canonical_implementation"));
    let mut r = entities();
    r.knowledge = "2026-01-01T00:00:00Z".into();
    assert_eq!(
        model.query(&r, &Access(true), &NoAuthority).unwrap()["items"],
        json!([])
    );
}

#[test]
fn hierarchy_is_filtered_and_unknown_versions_and_enum_fields_fail_closed() {
    let mut r = graph("prj-r");
    if let Query::Graph { predicate, .. } = &mut r.query {
        *predicate = Some(Predicate::PartOf);
    }
    let out = query(input("research"), &r);
    assert_eq!(out["items"].as_array().unwrap().len(), 3);
    assert!(!out.to_string().contains("obj-r"));
    let mut value = serde_json::to_value(&r).unwrap();
    value["query"]["direction"] = "sideways".into();
    assert!(serde_json::from_value::<Request>(value).is_err());
    let mut value = serde_json::to_value(&r).unwrap();
    value["extra"] = "unrecognized".into();
    assert!(serde_json::from_value::<Request>(value).is_err());
}
#[test]
fn exact_decision_authority_is_rechecked_for_cached_queries_and_cursors() {
    struct Authority(Envelope);
    impl DecisionAuthority for Authority {
        fn verify(&self, registry: &str, d: &Decision, ev: &[&Evidence]) -> bool {
            registry == self.0.registry_id
                && self.0.decisions.contains(d)
                && ev.len() == d.authorization_evidence_ids.len()
                && ev.iter().all(|e| self.0.evidence.contains(e))
        }
    }
    let mut e = input("decision");
    for d in &mut e.decisions {
        d.illustrative = false;
    }
    let authority = Authority(e.clone());
    let model = RegistryModel::query_snapshot(e).unwrap();
    let mut r = entities();
    r.limit = 1;
    let out = model.query(&r, &Access(true), &authority).unwrap();
    assert!(out.to_string().contains("canonical_implementation"));
    r.cursor = out["next_cursor"].as_str().map(str::to_owned);
    assert!(r.cursor.is_some());
    assert!(model.query(&r, &Access(true), &NoAuthority).is_err());
}

#[test]
fn shuffled_supporting_collections_preserve_complete_responses_and_cursor_pages() {
    struct ExactAuthority(Envelope);
    impl DecisionAuthority for ExactAuthority {
        fn verify(&self, registry: &str, decision: &Decision, evidence: &[&Evidence]) -> bool {
            registry == self.0.registry_id
                && self.0.decisions.contains(decision)
                && evidence.len() == decision.authorization_evidence_ids.len()
                && evidence.iter().all(|e| self.0.evidence.contains(e))
        }
    }
    for (name, root) in [
        ("research", "prj-r"),
        ("shared", "prj-a"),
        ("conflict", "prj-c"),
        ("decision", "cap-d"),
    ] {
        let mut original = input(name);
        for d in &mut original.decisions {
            d.illustrative = false;
        }
        let authority = ExactAuthority(original.clone());
        let mut shuffled = original.clone();
        shuffled.entities.reverse();
        shuffled.evidence.reverse();
        shuffled.claims.reverse();
        shuffled.decisions.reverse();
        shuffled.conflicts.reverse();
        shuffled.missing.reverse();
        let a = RegistryModel::query_snapshot(original).unwrap();
        let b = RegistryModel::query_snapshot(shuffled).unwrap();
        let mut requests = vec![
            entities(),
            graph(root),
            request(Query::Relationships {
                subject: None,
                predicate: None,
            }),
            request(Query::ExternalLinks {
                subject: root.into(),
            }),
        ];
        let mut paginated = entities();
        paginated.limit = 1;
        requests.push(paginated);
        for mut r in requests {
            loop {
                let expected = a.query(&r, &Access(true), &authority).unwrap();
                let actual = b.query(&r, &Access(true), &authority).unwrap();
                assert_eq!(expected["snapshot"], actual["snapshot"], "{name}");
                assert_eq!(expected["next_cursor"], actual["next_cursor"], "{name}");
                assert_eq!(expected, actual, "{name}: complete response");
                r.cursor = expected["next_cursor"].as_str().map(str::to_owned);
                if r.cursor.is_none() {
                    break;
                }
            }
        }
    }
}
