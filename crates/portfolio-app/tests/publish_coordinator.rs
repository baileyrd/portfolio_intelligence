use portfolio_app::publication::{repository_entity_id, Input};
use portfolio_app::publish_coordinator::*;
use portfolio_app::registry::*;
use portfolio_app::registry_store::RegistryStore;
use portfolio_app::sync::SyncRecord;
use portfolio_domain::content::{extract, ContentFile};
use portfolio_domain::registry::*;
use portfolio_domain::Result;
use sha2::{Digest, Sha256};

const T1: &str = "2026-11-10T10:00:00Z";
const T2: &str = "2026-11-11T10:00:00Z";
const T3: &str = "2026-11-12T10:00:00Z";
const DOC: &str = "## Capabilities\n- `gw`: Routes HTTP requests\n";

struct Access(bool);
impl RegistryAccess for Access {
    fn can_read(&self, _: &SourceRef) -> bool {
        self.0
    }
}
const ALLOW: Access = Access(true);
const DENY: Access = Access(false);

/// Test double with the real store's contract: validates, rechecks access, appends successors.
#[derive(Default)]
struct MemStore {
    history: Vec<Vec<u8>>,
    writes: usize,
    fail_next: bool,
    /// Commit, then report an error (ambiguous failure).
    land_then_fail: bool,
}
impl RegistryStore for MemStore {
    fn publish(
        &mut self,
        raw: &[u8],
        access: &impl RegistryAccess,
        authority: &impl DecisionAuthority,
    ) -> Result<bool> {
        if std::mem::take(&mut self.fail_next) {
            return Err("store unavailable".into());
        }
        let next: Envelope = serde_json::from_slice(raw)?;
        if next.contract != CONTRACT {
            return Err("unsupported schema".into());
        }
        RegistryModel::record_authorized(next.clone(), access, authority)?;
        if let Some(last) = self.history.last() {
            if last == raw {
                return Ok(false);
            }
            serde_json::from_slice::<Envelope>(last)?.validate_successor(&next)?;
        }
        self.history.push(raw.to_vec());
        self.writes += 1;
        if std::mem::take(&mut self.land_then_fail) {
            return Err("ack lost".into());
        }
        Ok(true)
    }
    fn restore(
        &self,
        _: &str,
        _: Option<&str>,
        _: &impl RegistryAccess,
        _: &impl DecisionAuthority,
    ) -> Result<RegistryModel> {
        Err("unused".into())
    }
    fn query_snapshot(&self, _: &str) -> Result<RegistryModel> {
        let raw = self.history.last().ok_or("registry unavailable")?;
        RegistryModel::query_snapshot(serde_json::from_slice(raw)?)
    }
    fn rebuild(&mut self, _: &impl RegistryAccess, _: &impl DecisionAuthority) -> Result<()> {
        Err("unused".into())
    }
}

#[derive(Default)]
struct MemJournal {
    entries: Vec<(Intent, State)>,
    /// Fail the next `advance` to this state (a crash at that point).
    crash_at: Option<State>,
}
impl PublicationJournal for MemJournal {
    fn pending(&self, id: &str) -> Result<Option<(Intent, State)>> {
        Ok(self
            .entries
            .iter()
            .rev()
            .find(|(i, s)| i.registry_id == id && !matches!(s, State::Acked | State::Aborted))
            .cloned())
    }
    fn record(&mut self, intent: Intent) -> Result<()> {
        self.entries.push((intent, State::Intent));
        Ok(())
    }
    fn advance(&mut self, id: &str, digest: &str, state: State) -> Result<()> {
        if self.crash_at == Some(state) {
            self.crash_at = None;
            return Err("crash".into());
        }
        let e = self
            .entries
            .iter_mut()
            .rev()
            .find(|(i, _)| i.registry_id == id && i.digest == digest)
            .ok_or("unknown intent")?;
        e.1 = state;
        Ok(())
    }
}

fn record(id: u64, name: &str) -> SyncRecord {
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
        retrieved_at: T1.into(),
    }
}
struct World {
    records: Vec<SyncRecord>,
    candidates: Vec<portfolio_domain::content::Candidate>,
}
fn world(doc: &str) -> World {
    let candidates = extract(&ContentFile {
        repository_id: repository_entity_id(1),
        path: "README.md".into(),
        commit: "c1".into(),
        blob_id: "b1".into(),
        text: doc.into(),
    })
    .0;
    World {
        records: vec![record(1, "alpha")],
        candidates,
    }
}
fn input<'a>(w: &'a World, at: &'a str) -> Input<'a> {
    Input {
        registry_id: "reg",
        scope_id: "scope",
        records: &w.records,
        sync_complete: true,
        candidates: &w.candidates,
        gaps: &[],
        retrieved_at: T1,
        recorded_at: at,
    }
}
fn coord() -> Coordinator<MemStore, MemJournal> {
    Coordinator::new(MemStore::default(), MemJournal::default())
}
fn head(c: &Coordinator<MemStore, MemJournal>) -> Envelope {
    serde_json::from_slice(c.store.history.last().unwrap()).unwrap()
}
fn publish(
    c: &mut Coordinator<MemStore, MemJournal>,
    prev: Option<&Envelope>,
    w: &World,
    at: &str,
) -> Result<Outcome> {
    c.publish(prev, &input(w, at), &ALLOW, &NoAuthority)
}

#[test]
fn publish_acks_and_identical_replay_is_a_no_op() {
    let mut c = coord();
    let w = world(DOC);
    assert_eq!(publish(&mut c, None, &w, T2).unwrap(), Outcome::Published);
    assert_eq!(c.journal.entries.len(), 1);
    assert_eq!(c.journal.entries[0].1, State::Acked);
    let h = head(&c);
    assert_eq!(
        publish(&mut c, Some(&h), &w, T3).unwrap(),
        Outcome::Unchanged
    );
    assert_eq!((c.store.writes, c.journal.entries.len()), (1, 1));
}

#[test]
fn crash_before_store_write_recovers_by_replaying_the_intent() {
    let mut c = coord();
    let w = world(DOC);
    c.journal.crash_at = Some(State::Published);
    // Seed the journal as a crash right after the intent was recorded, before any write.
    let mut other = coord();
    publish(&mut other, None, &w, T2).unwrap();
    let (intent, _) = other.journal.entries[0].clone();
    c.journal.record(intent).unwrap();
    assert_eq!(c.store.writes, 0);
    assert_eq!(
        c.recover("reg", &ALLOW, &NoAuthority)
            .unwrap_err()
            .to_string(),
        "crash"
    );
    assert_eq!(
        c.recover("reg", &ALLOW, &NoAuthority).unwrap(),
        Outcome::Recovered
    );
    assert_eq!(c.store.history, other.store.history);
    assert_eq!(c.journal.entries[0].1, State::Acked);
}

#[test]
fn crash_after_write_before_mark_recovers_without_a_second_write() {
    let mut c = coord();
    let w = world(DOC);
    c.journal.crash_at = Some(State::Published);
    assert!(publish(&mut c, None, &w, T2).is_err());
    assert_eq!((c.store.writes, c.journal.entries[0].1), (1, State::Intent));
    // Publishing again is refused until the pending intent is recovered.
    assert!(publish(&mut c, None, &w, T2).is_err());
    assert_eq!(
        c.recover("reg", &ALLOW, &NoAuthority).unwrap(),
        Outcome::Recovered
    );
    assert_eq!((c.store.writes, c.journal.entries[0].1), (1, State::Acked));
}

#[test]
fn crash_after_ack_leaves_nothing_to_recover() {
    let mut c = coord();
    publish(&mut c, None, &world(DOC), T2).unwrap();
    let before = c.store.history.clone();
    assert_eq!(
        c.recover("reg", &ALLOW, &NoAuthority).unwrap(),
        Outcome::Idle
    );
    assert_eq!(c.store.history, before);
}

#[test]
fn error_after_the_write_landed_still_acks() {
    let mut c = coord();
    c.store.land_then_fail = true;
    assert_eq!(
        publish(&mut c, None, &world(DOC), T2).unwrap(),
        Outcome::Published
    );
    assert_eq!((c.store.writes, c.journal.entries[0].1), (1, State::Acked));
}

#[test]
fn stale_writer_is_refused_with_no_write_and_no_journal_entry() {
    let mut c = coord();
    let w1 = world(DOC);
    publish(&mut c, None, &w1, T2).unwrap();
    let v1 = head(&c);
    let w2 = world("## Capabilities\n- `gw`: Routes HTTP requests\n- `cache`: Stores results\n");
    publish(&mut c, Some(&v1), &w2, T3).unwrap();
    let (writes, entries) = (c.store.writes, c.journal.entries.len());
    let w3 = world("## Capabilities\n- `auth`: Checks tokens\n");
    let err = publish(&mut c, Some(&v1), &w3, "2026-11-13T10:00:00Z").unwrap_err();
    assert!(err.to_string().contains("stale"));
    // A caller who thinks the registry is new is stale too.
    assert!(publish(&mut c, None, &w1, "2026-11-13T10:00:00Z").is_err());
    assert_eq!((c.store.writes, c.journal.entries.len()), (writes, entries));
}

#[test]
fn recovery_aborts_when_the_head_moved_since_the_intent() {
    let mut a = coord();
    let w = world(DOC);
    publish(&mut a, None, &w, T2).unwrap();
    let (mut intent, _) = a.journal.entries[0].clone();
    intent.base = Some("not-the-head".into());
    let mut c = coord();
    publish(
        &mut c,
        None,
        &world("## Capabilities\n- `other`: Something else\n"),
        T2,
    )
    .unwrap();
    c.journal.record(intent).unwrap();
    let writes = c.store.writes;
    assert!(c
        .recover("reg", &ALLOW, &NoAuthority)
        .unwrap_err()
        .to_string()
        .contains("stale"));
    assert_eq!(c.store.writes, writes);
    assert_eq!(c.journal.entries[1].1, State::Aborted);
    assert_eq!(
        c.recover("reg", &ALLOW, &NoAuthority).unwrap(),
        Outcome::Idle
    );
}

#[test]
fn failed_corrupt_and_unsupported_input_never_change_the_last_accepted_state() {
    let mut c = coord();
    let w = world(DOC);
    publish(&mut c, None, &w, T2).unwrap();
    let good = c.store.history.clone();
    let v1 = head(&c);
    let w2 = world("## Capabilities\n- `cache`: Stores results\n");
    // Store failure: aborted, nothing written, retry succeeds.
    c.store.fail_next = true;
    assert!(publish(&mut c, Some(&v1), &w2, T3).is_err());
    assert_eq!(c.store.history, good);
    assert_eq!(c.journal.entries[1].1, State::Aborted);
    // Corrupt sync bytes fail before anything is journalled.
    let mut bad = world("## Capabilities\n- `cache`: Stores results\n");
    bad.records[0].raw_json = bad.records[0].raw_json.replace("alpha", "alphx");
    assert!(publish(&mut c, Some(&v1), &bad, T3).is_err());
    // Unsupported schema.
    let mut old = v1.clone();
    old.contract = "portfolio-registry-model-v0".into();
    assert!(c
        .publish(Some(&old), &input(&w2, T3), &ALLOW, &NoAuthority)
        .is_err());
    assert_eq!(
        (c.store.history.clone(), c.journal.entries.len()),
        (good, 2)
    );
    assert_eq!(
        publish(&mut c, Some(&v1), &w2, T3).unwrap(),
        Outcome::Published
    );
}

#[test]
fn write_and_replay_recheck_current_grants() {
    let mut c = coord();
    let w = world(DOC);
    // No grant (or unavailable verification): refused, nothing journalled or written.
    assert!(c
        .publish(None, &input(&w, T2), &DENY, &NoAuthority)
        .is_err());
    assert_eq!((c.store.writes, c.journal.entries.len()), (0, 0));
    // A grant revoked after the intent was journalled blocks the replay.
    let mut other = coord();
    publish(&mut other, None, &w, T2).unwrap();
    c.journal
        .record(other.journal.entries[0].0.clone())
        .unwrap();
    assert!(c.recover("reg", &DENY, &NoAuthority).is_err());
    assert_eq!(c.store.writes, 0);
    assert_eq!(c.journal.entries[0].1, State::Intent);
    assert_eq!(
        c.recover("reg", &ALLOW, &NoAuthority).unwrap(),
        Outcome::Recovered
    );
}

#[test]
fn provenance_is_append_only_and_gap_labels_survive() {
    let mut c = coord();
    let w = world(DOC);
    let mut i = input(&w, T2);
    i.sync_complete = false;
    c.publish(None, &i, &ALLOW, &NoAuthority).unwrap();
    let v1 = head(&c);
    assert!(v1
        .missing
        .iter()
        .any(|m| m.dimension == "repository_inventory"));
    let w2 = world("## Capabilities\n- `gw`: Routes HTTP requests\n- `cache`: Stores results\n");
    publish(&mut c, Some(&v1), &w2, T3).unwrap();
    let v2 = head(&c);
    v1.validate_successor(&v2).unwrap();
    assert!(v1.evidence.iter().all(|e| v2.evidence.contains(e)));
    assert!(v1.claims.iter().all(|x| v2.claims.contains(x)));
    assert!(v2
        .missing
        .iter()
        .any(|m| m.dimension == "repository_inventory"));
}
