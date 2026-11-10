use portfolio_app::registry_transition::*;
use portfolio_domain::{registry::EntityKind, Portfolio};
use sha2::{Digest, Sha256};
fn input() -> (&'static [u8], Vec<IdentityMapping>) {
    let bytes = include_bytes!("../../../fixtures/portfolio-v1.json").as_slice();
    let old: Portfolio = serde_json::from_slice(bytes).unwrap();
    let digest = format!("{:x}", Sha256::digest(bytes));
    let mappings = old
        .projects
        .iter()
        .map(|p| (EntityKind::Project, &p.id))
        .chain(
            old.repositories
                .iter()
                .map(|r| (EntityKind::Repository, &r.id)),
        )
        .enumerate()
        .map(|(i, (kind, id))| IdentityMapping {
            snapshot_sha256: digest.clone(),
            kind,
            old_id: id.clone(),
            new_id: format!("explicit-{i}"),
        })
        .collect();
    (bytes, mappings)
}
#[test]
fn deterministic_digest_scoped_transition_preserves_original_bytes() {
    let (bytes, mappings) = input();
    let a = V1Transition::prepare(bytes, "registry", mappings.clone()).unwrap();
    let mut reverse = mappings;
    reverse.reverse();
    let b = V1Transition::prepare(bytes, "registry", reverse).unwrap();
    assert_eq!(a, b);
    assert_eq!(a.original_bytes(), bytes);
    assert_eq!(a.mappings().len(), 8);
    assert_eq!(a.registry_id(), "registry");
    assert_eq!(a.digest(), format!("{:x}", Sha256::digest(bytes)));
}
#[test]
fn invalid_collision_incomplete_and_cross_snapshot_mapping_leave_input_readable() {
    let (bytes, mappings) = input();
    let unchanged = bytes.to_vec();
    for mode in 0..5 {
        let mut m = mappings.clone();
        match mode {
            0 => m[0].snapshot_sha256 = "other".into(),
            1 => m[0].new_id = m[1].new_id.clone(),
            2 => {
                m.pop();
            }
            3 => m[0].kind = EntityKind::Capability,
            _ => m.push(m[0].clone()),
        };
        assert!(V1Transition::prepare(bytes, "registry", m).is_err());
        assert_eq!(bytes, unchanged);
        serde_json::from_slice::<Portfolio>(bytes)
            .unwrap()
            .validate()
            .unwrap();
    }
}
