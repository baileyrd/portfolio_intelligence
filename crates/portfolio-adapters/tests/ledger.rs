use portfolio_adapters::ledger_export::{parse_export, ExportError};
use portfolio_app::ledger::*;
use portfolio_domain::ledger::*;
use portfolio_domain::source::*;
use std::num::NonZeroU16;

const EXPORT: &[u8] = include_bytes!("../../../fixtures/ledger/export.json");

fn scope() -> SourceScope {
    SourceScope {
        source: SourceKind::Ledger,
        id: "evidence-1".into(),
    }
}

struct Fake(Result<SourceCapabilities, SourceReadError>);
impl LedgerPort for Fake {
    fn capabilities(&self, _: &SourceScope) -> Result<SourceCapabilities, SourceReadError> {
        self.0.clone()
    }
}
fn caps(major: u16, c: Vec<SourceCapability>) -> SourceCapabilities {
    SourceCapabilities {
        scope: scope(),
        versions: vec![SourceVersion {
            major: NonZeroU16::new(major).unwrap(),
            capabilities: c,
        }],
    }
}
const ALL: [SourceCapability; 2] = [
    SourceCapability::ListReferences,
    SourceCapability::RevisionIdentifiers,
];

#[test]
fn no_supported_contract_means_disabled_with_prerequisite() {
    match ledger_status(&DisabledLedger, &scope()) {
        LedgerStatus::Disabled { prerequisite } => assert_eq!(prerequisite, PREREQUISITE),
        other => panic!("{other:?}"),
    }
}

#[test]
fn available_unavailable_and_mismatch_stay_distinct() {
    assert_eq!(
        ledger_status(&Fake(Ok(caps(1, ALL.to_vec()))), &scope()),
        LedgerStatus::Available { major: 1 }
    );
    assert_eq!(
        ledger_status(&Fake(Ok(caps(2, ALL.to_vec()))), &scope()),
        LedgerStatus::VersionMismatch { offered: vec![2] }
    );
    assert_eq!(
        ledger_status(&Fake(Ok(caps(1, vec![]))), &scope()),
        LedgerStatus::Unavailable
    );
    assert_eq!(
        ledger_status(&Fake(Err(SourceReadError::Unavailable)), &scope()),
        LedgerStatus::Unavailable
    );
    assert_eq!(
        ledger_status(&Fake(Err(SourceReadError::Unauthorized)), &scope()),
        LedgerStatus::Unavailable
    );
}

#[test]
fn export_preserves_ids_times_scope_and_missingness() {
    let set = parse_export(EXPORT, &scope()).unwrap();
    assert_eq!(set.evidence[0].id, "ev-0001");
    assert_eq!(
        set.evidence[0].occurred_at.as_deref(),
        Some("2026-11-01T09:00:00Z")
    );
    assert_eq!(
        set.evidence[0].recorded_at.as_deref(),
        Some("2026-11-01T09:05:00Z")
    );
    assert_eq!(set.evidence[0].access_scope.as_deref(), Some("project-x"));
    assert!(set.evidence[1].occurred_at.is_none() && set.evidence[1].sha256.is_none());
}

#[test]
fn bad_exports_fail_explicitly() {
    assert_eq!(parse_export(b"x", &scope()), Err(ExportError::Malformed));
    let other = SourceScope {
        source: SourceKind::Ledger,
        id: "other".into(),
    };
    assert_eq!(parse_export(EXPORT, &other), Err(ExportError::WrongScope));
    let github = SourceScope {
        source: SourceKind::GitHub,
        id: "evidence-1".into(),
    };
    assert_eq!(parse_export(EXPORT, &github), Err(ExportError::WrongScope));
    let t = String::from_utf8_lossy(EXPORT).replace("ev-0002", "ev-0001");
    assert_eq!(
        parse_export(t.as_bytes(), &scope()),
        Err(ExportError::DuplicateId)
    );
    let t = String::from_utf8_lossy(EXPORT).replace("ev-0002", "");
    assert_eq!(
        parse_export(t.as_bytes(), &scope()),
        Err(ExportError::EmptyId)
    );
    let t = String::from_utf8_lossy(EXPORT).replace("aaaaaaaa", "zz");
    assert_eq!(
        parse_export(t.as_bytes(), &scope()),
        Err(ExportError::BadDigest)
    );
}
