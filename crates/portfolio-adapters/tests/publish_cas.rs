use portfolio_adapters::publication_journal::FileJournal;
use portfolio_adapters::registry::{ExpectedHead, RegistrySqliteStore};
use portfolio_app::publication::{map, repository_entity_id, Input};
use portfolio_app::publish_coordinator::*;
use portfolio_app::registry::{envelope_digest, NoAuthority, RegistryAccess};
use portfolio_app::registry_store::RegistryStore;
use portfolio_app::sync::SyncRecord;
use portfolio_domain::content::{extract, ContentFile};
use portfolio_domain::registry::{Envelope, SourceRef};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::PathBuf;

struct Open;
impl RegistryAccess for Open {
    fn can_read(&self, _: &SourceRef) -> bool {
        true
    }
}
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn temp(name: &str) -> Temp {
    let d = std::env::temp_dir().join(format!("pubcas-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    Temp(d)
}
fn registry(doc: &str, previous: Option<&Envelope>, at: &str) -> Envelope {
    let raw = r#"{"id":1,"name":"r1","owner":{"login":"o"},"private":true,"archived":false,"fork":false}"#;
    let records = [SyncRecord {
        id: 1,
        content_sha256: format!(
            "{:x}",
            Sha256::digest(
                serde_json::to_vec(&serde_json::from_str::<Value>(raw).unwrap()).unwrap()
            )
        ),
        raw_json: raw.into(),
        response_sha256: "r".into(),
        response_url: "https://api.github.com/x".into(),
        retrieved_at: "2026-11-10T10:00:00Z".into(),
    }];
    let candidates = extract(&ContentFile {
        repository_id: repository_entity_id(1),
        path: "README.md".into(),
        commit: "c1".into(),
        blob_id: "b1".into(),
        text: doc.into(),
    })
    .0;
    map(
        previous,
        &Input {
            registry_id: "reg",
            scope_id: "scope",
            records: &records,
            sync_complete: true,
            candidates: &candidates,
            gaps: &[],
            retrieved_at: "2026-11-10T10:00:00Z",
            recorded_at: at,
        },
    )
    .unwrap()
    .envelope
}
fn bytes(e: &Envelope) -> Vec<u8> {
    serde_json::to_vec(e).unwrap()
}
const A: &str = "## Capabilities\n- `gw`: Routes HTTP requests\n";
const B: &str = "## Capabilities\n- `gw`: Routes HTTP requests\n- `cache`: Stores results\n";
const T2: &str = "2026-11-11T10:00:00Z";
const T3: &str = "2026-11-12T10:00:00Z";

#[test]
fn compare_and_swap_refuses_a_moved_head_with_no_write() {
    let d = temp("cas");
    let mut store = RegistrySqliteStore::open(&d.0.join("r.sqlite")).unwrap();
    let v1 = registry(A, None, T2);
    assert!(store
        .publish_if_head(&bytes(&v1), None, &Open, &NoAuthority)
        .unwrap());
    // A writer that still believes there is no registry is refused.
    let v2 = registry(B, Some(&v1), T3);
    assert!(store
        .publish_if_head(&bytes(&v2), None, &Open, &NoAuthority)
        .is_err());
    assert_eq!(
        store
            .head_envelope("reg", &Open, &NoAuthority)
            .unwrap()
            .unwrap(),
        v1
    );
    // The writer that built on v1 succeeds; a second one built on v1 is now stale.
    let base = envelope_digest(&v1).unwrap();
    assert!(store
        .publish_if_head(&bytes(&v2), Some(&base), &Open, &NoAuthority)
        .unwrap());
    let rival = registry("## Capabilities\n- `auth`: Checks tokens\n", Some(&v1), T3);
    assert!(store
        .publish_if_head(&bytes(&rival), Some(&base), &Open, &NoAuthority)
        .is_err());
    assert_eq!(
        store
            .head_envelope("reg", &Open, &NoAuthority)
            .unwrap()
            .unwrap(),
        v2
    );
    assert_eq!(
        store.head_envelope("other", &Open, &NoAuthority).unwrap(),
        None
    );
}

#[test]
fn coordinator_over_sqlite_and_file_journal_survives_a_crash_before_the_write() {
    let d = temp("crash");
    let db = d.0.join("r.sqlite");
    let jpath = d.0.join("r.sqlite.journal");
    let v1 = registry(A, None, T2);
    // A crash right after the intent was recorded, before any store write.
    let raw = bytes(&v1);
    let mut j = FileJournal::new(jpath.clone());
    j.record(Intent {
        registry_id: "reg".into(),
        base: None,
        digest: format!("{:x}", Sha256::digest(&raw)),
        raw,
    })
    .unwrap();
    // A fresh process sees the pending intent and finishes it.
    let mut store = RegistrySqliteStore::open(&db).unwrap();
    let journal = FileJournal::new(jpath.clone());
    assert!(journal.pending("reg").unwrap().is_some());
    let mut c = Coordinator::new(
        ExpectedHead {
            store: &mut store,
            expected: None,
        },
        journal,
    );
    assert_eq!(
        c.recover("reg", &Open, &NoAuthority).unwrap(),
        Outcome::Recovered
    );
    assert_eq!(
        c.recover("reg", &Open, &NoAuthority).unwrap(),
        Outcome::Idle
    );
    assert!(FileJournal::new(jpath).pending("reg").unwrap().is_none());
    assert_eq!(
        store
            .head_envelope("reg", &Open, &NoAuthority)
            .unwrap()
            .unwrap(),
        v1
    );
}

#[test]
fn recovery_of_a_stale_intent_is_refused_with_no_write() {
    let d = temp("stale");
    let db = d.0.join("r.sqlite");
    let mut store = RegistrySqliteStore::open(&db).unwrap();
    let v1 = registry(A, None, T2);
    store.publish(&bytes(&v1), &Open, &NoAuthority).unwrap();
    // An intent that was built on "no registry" cannot be replayed over v1.
    let stale = registry(B, None, T3);
    let raw = bytes(&stale);
    let mut j = FileJournal::new(d.0.join("j"));
    j.record(Intent {
        registry_id: "reg".into(),
        base: None,
        digest: format!("{:x}", Sha256::digest(&raw)),
        raw,
    })
    .unwrap();
    let mut c = Coordinator::new(
        ExpectedHead {
            store: &mut store,
            expected: None,
        },
        j,
    );
    assert!(c
        .recover("reg", &Open, &NoAuthority)
        .unwrap_err()
        .to_string()
        .contains("stale"));
    assert_eq!(
        store
            .head_envelope("reg", &Open, &NoAuthority)
            .unwrap()
            .unwrap(),
        v1
    );
}

#[test]
fn journal_is_atomic_prunes_finished_intents_and_rejects_corruption() {
    let d = temp("journal");
    let path = d.0.join("j");
    let mut j = FileJournal::new(path.clone());
    let intent = |digest: &str| Intent {
        registry_id: "reg".into(),
        base: None,
        digest: digest.into(),
        raw: b"{}".to_vec(),
    };
    j.record(intent("a")).unwrap();
    j.advance("reg", "a", State::Acked).unwrap();
    assert!(j.pending("reg").unwrap().is_none());
    j.record(intent("b")).unwrap();
    assert_eq!(j.pending("reg").unwrap().unwrap().1, State::Intent);
    assert!(
        !d.0.join("j.journal.tmp").exists(),
        "temp file renamed away"
    );
    assert!(j.advance("reg", "missing", State::Acked).is_err());
    // Another registry's intents are not ours.
    assert!(j.pending("other").unwrap().is_none());
    std::fs::write(&path, b"{not json").unwrap();
    assert!(FileJournal::new(path).pending("reg").is_err());
}
