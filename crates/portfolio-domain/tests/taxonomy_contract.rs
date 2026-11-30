//! Golden vectors for `contracts/v2/TAXONOMY.md` (#1028 residual). Changing any expected ID is a
//! breaking contract change: persisted IDs and published registries depend on them.
use portfolio_domain::taxonomy::{capability_id, implementation_id, stable_id};
use serde::Deserialize;

#[derive(Deserialize)]
struct Fixture {
    contract: String,
    capabilities: Vec<Cap>,
    implementations: Vec<Imp>,
    rejected: Vec<Rejected>,
}
#[derive(Deserialize)]
struct Cap {
    registry: String,
    contract: String,
    id: String,
}
#[derive(Deserialize)]
struct Imp {
    registry: String,
    repository: String,
    locator: String,
    id: String,
}
#[derive(Deserialize)]
struct Rejected {
    parts: Vec<String>,
    why: String,
}

fn fixture() -> Fixture {
    serde_json::from_str(include_str!(
        "../../../contracts/v2/examples/taxonomy-ids.json"
    ))
    .expect("fixture parses")
}

#[test]
fn golden_ids_match_the_contract() {
    let f = fixture();
    assert_eq!(f.contract, "portfolio-capability-taxonomy-v1");
    for c in &f.capabilities {
        assert_eq!(capability_id(&c.registry, &c.contract).unwrap(), c.id);
    }
    for i in &f.implementations {
        assert_eq!(
            implementation_id(&i.registry, &i.repository, &i.locator).unwrap(),
            i.id
        );
    }
}

#[test]
fn fixture_covers_the_distinctness_cases() {
    let f = fixture();
    let ids: std::collections::BTreeSet<_> = f.capabilities.iter().map(|c| &c.id).collect();
    assert_eq!(
        ids.len(),
        f.capabilities.len(),
        "capability ids are distinct"
    );
    let ids: std::collections::BTreeSet<_> = f.implementations.iter().map(|i| &i.id).collect();
    assert_eq!(
        ids.len(),
        f.implementations.len(),
        "implementation ids are distinct"
    );
    // One locator in two repositories is two implementations.
    assert!(f.implementations.iter().any(|a| f
        .implementations
        .iter()
        .any(|b| a.locator == b.locator && a.repository != b.repository)));
    // One contract in two registries is two capabilities.
    assert!(f.capabilities.iter().any(|a| f
        .capabilities
        .iter()
        .any(|b| a.contract == b.contract && a.registry != b.registry)));
}

#[test]
fn rejected_inputs_fail_closed() {
    for r in fixture().rejected {
        let parts: Vec<&str> = r.parts.iter().map(String::as_str).collect();
        assert!(stable_id("cap", &parts).is_err(), "{}", r.why);
    }
}
