use portfolio_domain::source::*;
use std::num::NonZeroU16;

const EXAMPLES: &str = include_str!("../../../contracts/v1/examples/source-reads.json");

fn major(value: u16) -> NonZeroU16 {
    NonZeroU16::new(value).unwrap()
}

#[test]
fn source_read_fixtures_preserve_outcome_and_provenance() {
    let fixtures: serde_json::Value = serde_json::from_str(EXAMPLES).unwrap();
    let page: SourcePage = serde_json::from_value(fixtures["stale_page"].clone()).unwrap();
    assert_eq!(page.contract.scope.source, SourceKind::MillBoard);
    assert_eq!(page.contract.major, major(1));
    assert_eq!(
        page.freshness,
        SourceFreshness::Stale {
            observed_at: "2026-11-08T18:00:00Z".into()
        }
    );
    assert_eq!(page.retrieved_at, "2026-11-09T18:00:00Z");
    assert_eq!(page.records[0].revision.as_deref(), Some("rev-7"));
    assert_eq!(page.missing, [SourceMissingness::Unauthorized]);
    assert_eq!(page.next_cursor.as_deref(), Some("opaque-continuation"));
    assert_eq!(serde_json::to_value(&page).unwrap(), fixtures["stale_page"]);

    for (key, expected) in [
        ("unavailable", SourceReadError::Unavailable),
        ("unauthorized", SourceReadError::Unauthorized),
        ("version_mismatch", SourceReadError::UnsupportedVersion),
    ] {
        let fixture = fixtures[key].clone();
        assert!(serde_json::from_value::<SourcePage>(fixture.clone()).is_err());
        assert_eq!(
            serde_json::from_value::<SourceReadError>(fixture).unwrap(),
            expected
        );
    }
}

#[test]
fn negotiation_uses_the_highest_version_with_required_capabilities() {
    let scope = SourceScope {
        source: SourceKind::GitHub,
        id: "selected-repositories".into(),
    };
    let capabilities = SourceCapabilities {
        scope: scope.clone(),
        versions: vec![
            SourceVersion {
                major: major(1),
                capabilities: vec![SourceCapability::ListReferences],
            },
            SourceVersion {
                major: major(2),
                capabilities: vec![
                    SourceCapability::ListReferences,
                    SourceCapability::CursorPagination,
                ],
            },
            SourceVersion {
                major: major(3),
                capabilities: vec![SourceCapability::ListReferences],
            },
        ],
    };
    assert_eq!(
        capabilities
            .negotiate(
                &scope,
                &[major(3), major(1), major(2)],
                &[SourceCapability::CursorPagination],
            )
            .unwrap(),
        SourceContract {
            scope: scope.clone(),
            major: major(2)
        }
    );
    assert_eq!(
        capabilities.negotiate(&scope, &[major(4)], &[]),
        Err(SourceReadError::UnsupportedVersion)
    );
    assert_eq!(
        capabilities.negotiate(&scope, &[major(1)], &[SourceCapability::CursorPagination]),
        Err(SourceReadError::UnsupportedCapability)
    );

    for unrelated in [
        SourceScope {
            source: SourceKind::MillBoard,
            id: scope.id.clone(),
        },
        SourceScope {
            source: scope.source,
            id: "different-grant".into(),
        },
    ] {
        assert_eq!(
            capabilities.negotiate(&unrelated, &[major(2)], &[]),
            Err(SourceReadError::Unauthorized)
        );
    }
}
