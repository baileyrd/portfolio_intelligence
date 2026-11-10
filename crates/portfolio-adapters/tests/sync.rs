use portfolio_adapters::{github::*, sync::SyncSqliteStore};
use portfolio_app::sync::*;
use portfolio_domain::source::*;
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::PathBuf,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};
const ENDPOINT: &str = "/orgs/acme/repos";
const TOKEN: &str = "synthetic-secret-token";
const NOW: &str = "2026-11-10T06:00:00Z";
#[derive(Clone)]
struct Access(Rc<Cell<u32>>);
impl GitHubAccess for Access {
    fn revision(&self, _: &SourceScope) -> Option<String> {
        (self.0.get() > 0).then(|| self.0.get().to_string())
    }
}
struct NoWait;
impl GitHubPacer for NoWait {
    fn epoch_seconds(&self) -> u64 {
        0
    }
    fn cancelled(&self) -> bool {
        false
    }
    fn wait(&self, _: std::time::Duration) -> bool {
        panic!("single-attempt fixtures never wait")
    }
}
fn once() -> RetryPolicy {
    let zero = std::time::Duration::ZERO;
    RetryPolicy::new(1, zero, zero, zero).unwrap()
}
struct Clock;
impl GitHubClock for Clock {
    fn now(&self) -> String {
        NOW.into()
    }
}
struct Step {
    page: u32,
    conditional: Option<&'static str>,
    response: Option<MetadataResponse>,
    revoke: bool,
}
#[derive(Clone)]
struct Transport {
    steps: Rc<RefCell<VecDeque<Step>>>,
    access: Access,
}
impl GitHubTransport for Transport {
    fn get(
        &self,
        r: &MetadataRequest,
        c: &GitHubCredential,
    ) -> Result<MetadataResponse, TransportError> {
        let s = self
            .steps
            .borrow_mut()
            .pop_front()
            .expect("unexpected request");
        assert_eq!(
            r.url(),
            format!(
                "https://api.github.com{ENDPOINT}?per_page=100&page={}",
                s.page
            )
        );
        assert_eq!(r.if_none_match(), s.conditional);
        assert_eq!(c.bearer(), TOKEN);
        assert!(!r.follow_redirects());
        assert!(!format!("{r:?} {c:?}").contains(TOKEN));
        if s.revoke {
            self.access.0.set(0);
        }
        s.response.ok_or(TransportError::Failed)
    }
}
fn row(id: u64, name: &str) -> Value {
    json!({"id":id,"owner":{"login":"acme"},"name":name,"private":true,"archived":false,"fork":false,"updated_at":"2026-11-09T00:00:00Z"})
}
fn response(page: u32, rows: Vec<Value>, next: bool, etag: Option<&str>) -> Step {
    Step {
        page,
        conditional: None,
        revoke: false,
        response: Some(MetadataResponse {
            status: 200,
            body: serde_json::to_vec(&rows).unwrap(),
            etag: etag.map(str::to_owned),
            link: next.then(|| {
                format!(
                    "<https://api.github.com{ENDPOINT}?per_page=100&page={}>; rel=\"next\"",
                    page + 1
                )
            }),
            rate: RateHeaders::default(),
        }),
    }
}
fn fail(page: u32) -> Step {
    Step {
        page,
        conditional: None,
        response: None,
        revoke: false,
    }
}
fn not_modified(page: u32, tag: &'static str) -> Step {
    Step {
        page,
        conditional: Some(tag),
        revoke: false,
        response: Some(MetadataResponse {
            status: 304,
            body: vec![],
            link: None,
            etag: None,
            rate: RateHeaders::default(),
        }),
    }
}
/// The single configured endpoint stopped: reported stale, never complete.
fn assert_stale(result: SyncResult<SyncProgress>, reason: Interruption) {
    let progress = result.unwrap();
    assert!(!progress.is_complete());
    assert_eq!(
        progress.endpoints,
        vec![EndpointReport {
            endpoint: ENDPOINT.into(),
            status: EndpointStatus::Stale(reason),
        }]
    );
}
type Adapter = GitHubAdapter<Transport, Access, Clock, NoWait>;
fn adapter(steps: Vec<Step>) -> (Adapter, Transport) {
    let access = Access(Rc::new(Cell::new(1)));
    let t = Transport {
        steps: Rc::new(RefCell::new(steps.into())),
        access: access.clone(),
    };
    (
        GitHubAdapter::new(
            policy(),
            GitHubCredential::new(TOKEN.into()).unwrap(),
            t.clone(),
            access,
            Clock,
            once(),
            NoWait,
        )
        .unwrap(),
        t,
    )
}
fn policy() -> GitHubPolicy {
    GitHubPolicy {
        scope: SourceScope {
            source: SourceKind::GitHub,
            id: "synthetic-private-scope".into(),
        },
        organizations: BTreeSet::from(["acme".into()]),
        public_users: BTreeSet::new(),
        allowed_owners: BTreeSet::from(["acme".into()]),
        repository_ids: BTreeSet::from([1, 2, 3]),
        repositories: BTreeMap::new(),
    }
}
struct Db(PathBuf);
impl Db {
    fn new() -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        Self(std::env::temp_dir().join(format!(
            "portfolio-sync-{}-{}.sqlite",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        )))
    }
    fn open(&self) -> SyncSqliteStore {
        SyncSqliteStore::open(&self.0).unwrap()
    }
    fn sql(&self) -> Connection {
        Connection::open(&self.0).unwrap()
    }
    fn count(&self, table: &str) -> i64 {
        self.sql()
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }
}
impl Drop for Db {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
#[test]
fn interruption_restart_overlap_and_replay_preserve_all_inputs() {
    let db = Db::new();
    let (a, t) = adapter(vec![
        response(1, vec![row(1, "old")], true, Some("\"p1\"")),
        fail(2),
    ]);
    let binding = a.binding().unwrap();
    assert_stale(synchronize(&a, &mut db.open()), Interruption::Unavailable);
    assert_eq!(
        db.open().checkpoint(&binding, ENDPOINT).unwrap().next_page,
        2
    );
    assert_eq!(db.count("inputs"), 1);
    t.steps.borrow_mut().extend([
        response(
            2,
            vec![row(1, "old"), row(2, "two"), row(1, "renamed")],
            true,
            Some("\"p2\""),
        ),
        response(3, vec![row(3, "three")], false, None),
    ]);
    let mut store = db.open();
    let progress = synchronize(&a, &mut store).unwrap();
    assert_eq!(progress.committed_pages, 2);
    assert_eq!(progress.new_inputs, 3);
    let inputs = store.inputs(&a).unwrap();
    assert_eq!(inputs.len(), 4);
    assert!(inputs
        .iter()
        .any(|r| r.id == 1 && r.raw_json.contains("renamed")));
    assert!(store.checkpoint(&binding, ENDPOINT).unwrap().complete);
    t.steps.borrow_mut().extend([
        not_modified(1, "\"p1\""),
        not_modified(2, "\"p2\""),
        response(3, vec![row(3, "three")], false, None),
    ]);
    let p = synchronize(&a, &mut store).unwrap();
    assert_eq!(p.new_inputs, 0);
    assert_eq!(p.not_modified, 2);
    assert_eq!(db.count("inputs"), 4);
    assert_eq!(db.count("page_evidence"), 3);
    assert!(t.steps.borrow().is_empty());
}
#[test]
fn revision_changes_and_unchanged_bytes_or_json_skip_reanalysis() {
    let db = Db::new();
    let (a, t) = adapter(vec![response(1, vec![row(1, "one")], false, None)]);
    let mut s = db.open();
    assert_eq!(synchronize(&a, &mut s).unwrap().new_inputs, 1);
    let mut whitespace = response(1, vec![], false, Some("\"new-tag\""));
    whitespace.response.as_mut().unwrap().body = format!("[  {} \n]", row(1, "one")).into_bytes();
    t.steps.borrow_mut().push_back(whitespace);
    assert_eq!(synchronize(&a, &mut s).unwrap().new_inputs, 0);
    let mut changed = row(1, "one");
    changed["updated_at"] = json!("2026-11-10T00:00:00Z");
    let mut next = response(1, vec![changed], false, None);
    next.conditional = Some("\"new-tag\"");
    t.steps.borrow_mut().push_back(next);
    assert_eq!(synchronize(&a, &mut s).unwrap().new_inputs, 1);
    assert_eq!(db.count("page_evidence"), 3);
    assert_eq!(db.count("inputs"), 2);
}
#[test]
fn failing_checkpoint_write_rolls_back_all_data_and_cache() {
    let db = Db::new();
    let (a, t) = adapter(vec![
        response(1, vec![row(1, "one")], true, Some("\"one\"")),
        fail(2),
    ]);
    let mut s = db.open();
    assert_stale(synchronize(&a, &mut s), Interruption::Unavailable);
    db.sql().execute_batch("CREATE TRIGGER fail_checkpoint BEFORE UPDATE ON checkpoints BEGIN SELECT RAISE(ABORT,'synthetic failure'); END;").unwrap();
    t.steps
        .borrow_mut()
        .push_back(response(2, vec![row(2, "two")], false, Some("\"two\"")));
    assert!(synchronize(&a, &mut s).is_err());
    assert_eq!(db.count("inputs"), 1);
    assert_eq!(db.count("pages"), 1);
    assert_eq!(db.count("page_evidence"), 1);
    assert_eq!(
        s.checkpoint(&a.binding().unwrap(), ENDPOINT)
            .unwrap()
            .next_page,
        2
    );
    db.sql()
        .execute_batch("DROP TRIGGER fail_checkpoint;")
        .unwrap();
    t.steps
        .borrow_mut()
        .push_back(response(2, vec![row(2, "two")], false, Some("\"two\"")));
    assert_eq!(synchronize(&a, &mut s).unwrap().new_inputs, 1);
    assert_eq!(db.count("inputs"), 2);
}
#[test]
fn failing_input_write_never_advances_checkpoint() {
    let db = Db::new();
    let mut s = db.open();
    db.sql().execute_batch("CREATE TRIGGER fail_input BEFORE INSERT ON inputs BEGIN SELECT RAISE(ABORT,'synthetic failure'); END;").unwrap();
    let (a, _) = adapter(vec![response(1, vec![row(1, "one")], false, None)]);
    assert!(synchronize(&a, &mut s).is_err());
    for table in ["inputs", "pages", "page_evidence", "checkpoints"] {
        assert_eq!(db.count(table), 0);
    }
}
#[test]
fn access_loss_does_not_delete_or_expose_old_evidence() {
    let db = Db::new();
    let (a, t) = adapter(vec![response(
        1,
        vec![row(1, "one")],
        false,
        Some("\"old\""),
    )]);
    let mut s = db.open();
    synchronize(&a, &mut s).unwrap();
    t.access.0.set(0);
    assert_eq!(s.inputs(&a).unwrap_err(), SourceReadError::Unauthorized);
    assert_eq!(
        synchronize(&a, &mut s).unwrap_err(),
        SourceReadError::Unauthorized
    );
    assert_eq!(db.count("inputs"), 1);
    t.access.0.set(2);
    assert!(s.inputs(&a).unwrap().is_empty());
    // Restoring access with a new grant cannot reuse the old ETag/checkpoint.
    t.steps
        .borrow_mut()
        .push_back(response(1, vec![row(1, "one")], false, None));
    assert_eq!(synchronize(&a, &mut s).unwrap().new_inputs, 1);
    assert_eq!(db.count("inputs"), 2);
}
#[test]
fn policy_or_scope_change_starts_without_conditional_state() {
    let db = Db::new();
    let (a, _) = adapter(vec![response(
        1,
        vec![row(1, "one")],
        false,
        Some("\"old\""),
    )]);
    let mut s = db.open();
    synchronize(&a, &mut s).unwrap();
    // Independent constructor permits different trusted configuration.
    let p = GitHubPolicy {
        scope: SourceScope {
            source: SourceKind::GitHub,
            id: "another-scope".into(),
        },
        organizations: BTreeSet::from(["acme".into()]),
        public_users: BTreeSet::new(),
        allowed_owners: BTreeSet::from(["acme".into()]),
        repository_ids: BTreeSet::from([1]),
        repositories: BTreeMap::new(),
    };
    let access = Access(Rc::new(Cell::new(1)));
    let t = Transport {
        steps: Rc::new(RefCell::new(
            vec![response(1, vec![row(1, "one")], false, None)].into(),
        )),
        access: access.clone(),
    };
    let b = GitHubAdapter::new(
        p,
        GitHubCredential::new(TOKEN.into()).unwrap(),
        t,
        access,
        Clock,
        once(),
        NoWait,
    )
    .unwrap();
    assert_ne!(a.binding().unwrap(), b.binding().unwrap());
    assert_eq!(synchronize(&b, &mut s).unwrap().new_inputs, 1);
}
#[test]
fn authorization_changed_during_transport_prevents_commit() {
    let db = Db::new();
    let mut step = response(1, vec![row(1, "one")], false, None);
    step.revoke = true;
    let (a, _) = adapter(vec![step]);
    assert_eq!(
        synchronize(&a, &mut db.open()).unwrap_err(),
        SourceReadError::Unauthorized
    );
    assert_eq!(db.count("inputs"), 0);
    assert_eq!(db.count("checkpoints"), 0);
}
#[test]
fn stale_writer_and_late_authorization_failure_roll_back() {
    let db = Db::new();
    let mut s = db.open();
    let (a, _) = adapter(vec![response(1, vec![row(1, "one")], false, None)]);
    let binding = a.binding().unwrap();
    let Refresh::Modified(page) = a.fetch(ENDPOINT, 1, None).unwrap() else {
        panic!()
    };
    let calls = Cell::new(0);
    let verify = || {
        calls.set(calls.get() + 1);
        if calls.get() == 2 {
            Err(SourceReadError::Unauthorized)
        } else {
            Ok(())
        }
    };
    assert_eq!(
        s.commit(
            &binding,
            ENDPOINT,
            &Checkpoint::default(),
            &page,
            NOW,
            &verify
        )
        .unwrap_err(),
        SourceReadError::Unauthorized
    );
    assert_eq!(db.count("inputs"), 0);
    assert_eq!(db.count("pages"), 0);
    assert_eq!(db.count("checkpoints"), 0);
    let mut other = db.open();
    other
        .commit(
            &binding,
            ENDPOINT,
            &Checkpoint::default(),
            &page,
            NOW,
            &|| Ok(()),
        )
        .unwrap();
    assert_eq!(
        s.commit(
            &binding,
            ENDPOINT,
            &Checkpoint::default(),
            &page,
            NOW,
            &|| Ok(())
        )
        .unwrap_err(),
        SourceReadError::InvalidCursor
    );
    assert_eq!(db.count("inputs"), 1);
}
#[test]
fn unavailable_response_preserves_prior_data_and_checkpoint() {
    for status in [403, 404, 429, 500, 301] {
        let db = Db::new();
        let (a, t) = adapter(vec![response(
            1,
            vec![row(1, "one")],
            false,
            Some("\"one\""),
        )]);
        let mut s = db.open();
        synchronize(&a, &mut s).unwrap();
        let before = s.checkpoint(&a.binding().unwrap(), ENDPOINT).unwrap();
        t.steps.borrow_mut().push_back(Step {
            page: 1,
            conditional: Some("\"one\""),
            revoke: false,
            response: Some(MetadataResponse {
                status,
                body: vec![],
                link: None,
                etag: None,
                rate: RateHeaders::default(),
            }),
        });
        let reason = match status {
            429 => Interruption::RateLimited,
            500 => Interruption::Unavailable,
            _ => Interruption::Inaccessible,
        };
        assert_stale(synchronize(&a, &mut s), reason);
        assert_eq!(
            s.checkpoint(&a.binding().unwrap(), ENDPOINT).unwrap(),
            before
        );
        assert_eq!(db.count("inputs"), 1);
    }
}
#[test]
fn invalid_304_and_cache_corruption_cannot_advance() {
    let db = Db::new();
    let mut step = not_modified(1, "\"unsent\"");
    step.conditional = None;
    let (a, _) = adapter(vec![step]);
    assert_eq!(
        synchronize(&a, &mut db.open()).unwrap_err(),
        SourceReadError::Unavailable
    );
    assert_eq!(db.count("checkpoints"), 0);
    let (a, _) = adapter(vec![response(
        1,
        vec![row(1, "one")],
        false,
        Some("\"one\""),
    )]);
    let mut s = db.open();
    synchronize(&a, &mut s).unwrap();
    db.sql()
        .execute("UPDATE pages SET payload='{}'", [])
        .unwrap();
    assert_eq!(
        synchronize(&a, &mut s).unwrap_err(),
        SourceReadError::Unavailable
    );
    assert_eq!(db.count("inputs"), 1);
}
#[test]
fn cache_revalidation_preserves_evidence_and_records_check_time() {
    let db = Db::new();
    let (a, t) = adapter(vec![response(
        1,
        vec![row(1, "one")],
        false,
        Some("\"one\""),
    )]);
    let mut s = db.open();
    synchronize(&a, &mut s).unwrap();
    let before = s.inputs(&a).unwrap();
    let mut step = not_modified(1, "\"one\"");
    step.response.as_mut().unwrap().etag = Some("W/\"one\"".into());
    t.steps.borrow_mut().push_back(step);
    assert_eq!(synchronize(&a, &mut s).unwrap().not_modified, 1);
    assert_eq!(s.inputs(&a).unwrap(), before);
    let cached = s
        .cached(&a.binding().unwrap(), ENDPOINT, 1)
        .unwrap()
        .unwrap();
    assert_eq!(cached.etag.as_deref(), Some("W/\"one\""));
    let checked: String = db
        .sql()
        .query_row("SELECT checked_at FROM pages", [], |r| r.get(0))
        .unwrap();
    assert_eq!(checked, NOW);
    assert_eq!(db.count("page_evidence"), 1);
}
#[test]
fn persist_only_authorized_raw_rows_with_exact_provenance() {
    let db = Db::new();
    let permitted = row(1, "one");
    let foreign = row(999, "outside-private-source");
    let mut transferred = row(2, "outside-owner");
    transferred["owner"]["login"] = json!("foreign");
    let (a, _) = adapter(vec![response(
        1,
        vec![permitted.clone(), foreign, transferred],
        false,
        None,
    )]);
    let mut s = db.open();
    synchronize(&a, &mut s).unwrap();
    let inputs = s.inputs(&a).unwrap();
    assert_eq!(inputs.len(), 1);
    assert_eq!(inputs[0].raw_json, permitted.to_string());
    assert_eq!(inputs[0].retrieved_at, NOW);
    assert_eq!(inputs[0].response_sha256.len(), 64);
    assert!(inputs[0].response_url.ends_with("?per_page=100&page=1"));
    let cached = s
        .cached(&a.binding().unwrap(), ENDPOINT, 1)
        .unwrap()
        .unwrap();
    assert_eq!(cached.unavailable, vec![2]);
    let bytes = std::fs::read(&db.0).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    for excluded in ["outside-private-source", "outside-owner", TOKEN] {
        assert!(!text.contains(excluded));
    }
}
#[test]
fn decoded_credential_echo_and_invalid_etag_are_not_persisted() {
    for attack in [0, 1] {
        let db = Db::new();
        let mut r = row(1, "one");
        if attack == 0 {
            r["description"] = json!(TOKEN);
        }
        let mut step = response(1, vec![r], false, None);
        if attack == 0 {
            let response = step.response.as_mut().unwrap();
            response.body = String::from_utf8(response.body.clone())
                .unwrap()
                .replace("synthetic-secret-token", "\\u0073ynthetic-secret-token")
                .into_bytes();
        } else {
            step.response.as_mut().unwrap().etag = Some("\"bad\"\r\nX: attack".into());
        }
        let (a, _) = adapter(vec![step]);
        assert_eq!(
            synchronize(&a, &mut db.open()).unwrap_err(),
            SourceReadError::Unavailable
        );
        assert_eq!(db.count("inputs"), 0);
    }
}
#[test]
fn future_and_existing_other_databases_remain_unchanged() {
    for version in [1, 2] {
        let db = Db::new();
        let c = db.sql();
        c.execute_batch(
            "CREATE TABLE unrelated(value TEXT); INSERT INTO unrelated VALUES('preserved');",
        )
        .unwrap();
        c.pragma_update(None, "user_version", version).unwrap();
        drop(c);
        let before = std::fs::read(&db.0).unwrap();
        assert!(SyncSqliteStore::open(&db.0).is_err());
        assert_eq!(std::fs::read(&db.0).unwrap(), before);
    }
}
#[test]
fn shrinking_enumeration_preserves_prior_inputs_as_history() {
    let db = Db::new();
    let (a, t) = adapter(vec![response(
        1,
        vec![row(1, "one"), row(2, "two")],
        false,
        None,
    )]);
    let mut s = db.open();
    synchronize(&a, &mut s).unwrap();
    t.steps
        .borrow_mut()
        .push_back(response(1, vec![], false, None));
    assert_eq!(synchronize(&a, &mut s).unwrap().new_inputs, 0);
    assert_eq!(s.inputs(&a).unwrap().len(), 2);
}

#[test]
fn malformed_304_metadata_and_lost_etag_fail_or_clear_consistently() {
    for bad in [0, 1] {
        let db = Db::new();
        let (a, t) = adapter(vec![response(
            1,
            vec![row(1, "one")],
            false,
            Some("\"one\""),
        )]);
        let mut s = db.open();
        synchronize(&a, &mut s).unwrap();
        let mut step = not_modified(1, "\"one\"");
        if bad == 0 {
            step.response.as_mut().unwrap().body = b"[]".to_vec();
        } else {
            step.response.as_mut().unwrap().link =
                Some("<https://evil.invalid>; rel=\"next\"".into());
        }
        t.steps.borrow_mut().push_back(step);
        assert_eq!(
            synchronize(&a, &mut s).unwrap_err(),
            SourceReadError::Unavailable
        );
        assert_eq!(db.count("page_evidence"), 1);
        assert_eq!(db.count("inputs"), 1);
    }
    let db = Db::new();
    let (a, t) = adapter(vec![response(
        1,
        vec![row(1, "one")],
        false,
        Some("\"one\""),
    )]);
    let mut s = db.open();
    synchronize(&a, &mut s).unwrap();
    let mut step = response(1, vec![row(1, "one")], false, None);
    step.conditional = Some("\"one\"");
    t.steps.borrow_mut().push_back(step);
    assert_eq!(synchronize(&a, &mut s).unwrap().new_inputs, 0);
    t.steps
        .borrow_mut()
        .push_back(response(1, vec![row(1, "one")], false, None));
    assert_eq!(synchronize(&a, &mut s).unwrap().new_inputs, 0);
}

#[test]
fn damaged_checkpoint_fails_before_request_or_data_loss() {
    let db = Db::new();
    let (a, _) = adapter(vec![response(1, vec![row(1, "one")], true, None), fail(2)]);
    let mut s = db.open();
    assert_stale(synchronize(&a, &mut s), Interruption::Unavailable);
    db.sql()
        .execute("UPDATE checkpoints SET payload='{}'", [])
        .unwrap();
    assert_eq!(
        synchronize(&a, &mut s).unwrap_err(),
        SourceReadError::Unavailable
    );
    assert_eq!(db.count("inputs"), 1);
}

#[test]
fn explicit_route_is_conditional_and_expected_identity_bound() {
    struct Explicit(RefCell<VecDeque<MetadataResponse>>);
    impl GitHubTransport for Explicit {
        fn get(
            &self,
            r: &MetadataRequest,
            _: &GitHubCredential,
        ) -> Result<MetadataResponse, TransportError> {
            assert_eq!(r.url(), "https://api.github.com/repos/acme/one");
            assert_eq!(
                r.if_none_match(),
                if self.0.borrow().len() == 2 {
                    None
                } else {
                    Some("\"explicit\"")
                }
            );
            Ok(self.0.borrow_mut().pop_front().unwrap())
        }
    }
    let scope = SourceScope {
        source: SourceKind::GitHub,
        id: "explicit-private-source".into(),
    };
    let p = GitHubPolicy {
        scope,
        organizations: BTreeSet::new(),
        public_users: BTreeSet::new(),
        allowed_owners: BTreeSet::from(["acme".into()]),
        repository_ids: BTreeSet::from([1, 2]),
        repositories: BTreeMap::from([("acme/one".into(), 1)]),
    };
    let t = Explicit(RefCell::new(
        vec![
            MetadataResponse {
                status: 200,
                body: serde_json::to_vec(&row(1, "one")).unwrap(),
                link: None,
                etag: Some("\"explicit\"".into()),
                rate: RateHeaders::default(),
            },
            MetadataResponse {
                status: 200,
                body: serde_json::to_vec(&row(2, "reused-name")).unwrap(),
                link: None,
                etag: None,
                rate: RateHeaders::default(),
            },
        ]
        .into(),
    ));
    let a = GitHubAdapter::new(
        p,
        GitHubCredential::new(TOKEN.into()).unwrap(),
        t,
        Access(Rc::new(Cell::new(1))),
        Clock,
        once(),
        NoWait,
    )
    .unwrap();
    let db = Db::new();
    let mut s = db.open();
    assert_eq!(synchronize(&a, &mut s).unwrap().new_inputs, 1);
    assert_eq!(
        synchronize(&a, &mut s).unwrap_err(),
        SourceReadError::Unavailable
    );
    assert_eq!(db.count("inputs"), 1);
    assert!(a.fetch("/repos/acme/unconfigured", 1, None).is_err());
    assert!(a.fetch("/repos/acme/one", 2, None).is_err());
}

fn assert_duplicate_page_rejected(fragment: &str) {
    // Keep escapes and duplicate members on the wire: Value construction would
    // itself discard the overwritten member before the adapter sees it.
    let ordinary = row(1, "one").to_string();
    let ambiguous = format!("{},{} }}", &ordinary[..ordinary.len() - 1], fragment);
    assert_raw_page_rejected(&ambiguous);
}
fn assert_raw_page_rejected(raw_row: &str) {
    let ordinary = row(1, "one").to_string();
    let mut step = response(1, vec![], false, Some("\"ambiguous\""));
    let body = format!("[{ordinary},{raw_row}]").into_bytes();
    assert!(!body
        .windows(TOKEN.len())
        .any(|bytes| bytes == TOKEN.as_bytes()));
    step.response.as_mut().unwrap().body = body;
    let db = Db::new();
    let (a, _) = adapter(vec![step]);
    let result = synchronize(&a, &mut db.open());
    let counts: Vec<_> = ["inputs", "pages", "page_evidence", "checkpoints"]
        .iter()
        .map(|table| (*table, db.count(table)))
        .collect();
    assert!(
        matches!(result, Err(SourceReadError::Unavailable))
            && counts.iter().all(|(_, count)| *count == 0),
        "unsafe raw row must fail with no committed state; result={result:?}, counts={counts:?}"
    );
}

#[test]
fn duplicate_top_level_string_cannot_hide_escaped_credential() {
    assert_duplicate_page_rejected(
        r#""description":"\u0073ynthetic-secret-token","description":"safe""#,
    );
}
#[test]
fn duplicate_nested_string_cannot_hide_escaped_credential() {
    assert_duplicate_page_rejected(
        r#""metadata":{"description":"\u0073ynthetic-secret-token","description":"safe"}"#,
    );
}
#[test]
fn escaped_equivalent_keys_cannot_hide_overwritten_value() {
    assert_duplicate_page_rejected(
        r#""description":"\u0073ynthetic-secret-token","\u0064escription":"safe""#,
    );
}
#[test]
fn duplicate_object_replaced_by_string_cannot_hide_nested_credential() {
    assert_duplicate_page_rejected(
        r#""metadata":{"description":"\u0073ynthetic-secret-token"},"metadata":"safe""#,
    );
}
#[test]
fn duplicate_string_replaced_by_object_cannot_hide_credential() {
    assert_duplicate_page_rejected(
        r#""metadata":"\u0073ynthetic-secret-token","metadata":{"description":"safe"}"#,
    );
}
#[test]
fn nested_escaped_equivalent_keys_in_arrays_are_ambiguous() {
    assert_duplicate_page_rejected(
        r#""metadata":[{"description":{"nested":"\u0073ynthetic-secret-token"},"\u0064escription":{}}]"#,
    );
}
#[test]
fn duplicate_keys_without_credentials_also_fail_closed() {
    assert_duplicate_page_rejected(r#""description":"first","description":"safe""#);
}

#[test]
fn valid_raw_rows_keep_bytes_and_deduplicate_key_order_and_escapes() {
    let mut original_value = row(1, "one");
    original_value["extra"] = json!([null, -3, 4.5]);
    let original = original_value.to_string();
    let first = format!(
        "{} , \"metadata\" : [{{\"note\": \"safe\", \"nested\": {{\"x\":true}}}}] }}",
        &original[..original.len() - 1]
    );
    let second = r#"{ "extra":[null,-3,4.5], "metadata":[{"nested":{"x":true},"note":"\u0073afe"}], "updated_at":"2026-11-09T00:00:00Z", "private":true, "owner":{"login":"acme"}, "name":"one", "id":1, "fork":false, "archived":false }"#;
    let mut first_step = response(1, vec![], false, None);
    first_step.response.as_mut().unwrap().body = format!("[\n {first} \n]").into_bytes();
    let mut second_step = response(1, vec![], false, None);
    second_step.response.as_mut().unwrap().body = format!("[{second}]").into_bytes();
    let db = Db::new();
    let (a, _) = adapter(vec![first_step, second_step]);
    let mut store = db.open();
    assert_eq!(synchronize(&a, &mut store).unwrap().new_inputs, 1);
    assert_eq!(store.inputs(&a).unwrap()[0].raw_json, first);
    assert_eq!(synchronize(&a, &mut store).unwrap().new_inputs, 0);
    let cached = store
        .cached(&a.binding().unwrap(), ENDPOINT, 1)
        .unwrap()
        .unwrap();
    assert_eq!(cached.records[0].raw_json, second);
    assert_eq!(
        cached.records[0].content_sha256,
        store.inputs(&a).unwrap()[0].content_sha256
    );
    assert_eq!(db.count("page_evidence"), 2);
}

#[test]
fn corrected_parser_never_reuses_previous_parser_cache_or_inputs() {
    use sha2::{Digest, Sha256};
    for version in ["github-sync-v1", "github-sync-v2"] {
        let (a, _) = adapter(vec![
            response(1, vec![row(1, "one")], false, Some("\"old-parser\"")),
            response(1, vec![row(1, "one")], false, None),
        ]);
        let old_binding = format!(
            "{:x}",
            Sha256::digest(format!("{version}:{:?}:{:?}", policy(), "1").as_bytes())
        );
        assert_ne!(a.binding().unwrap(), old_binding);
        let Refresh::Modified(page) = a.fetch(ENDPOINT, 1, None).unwrap() else {
            panic!()
        };
        let db = Db::new();
        let mut s = db.open();
        s.commit(
            &old_binding,
            ENDPOINT,
            &Checkpoint::default(),
            &page,
            NOW,
            &|| Ok(()),
        )
        .unwrap();
        assert!(s.inputs(&a).unwrap().is_empty());
        // The fake transport requires an unconditional page-one request, despite
        // the old parser's complete checkpoint and cached validator at the same URL.
        assert_eq!(synchronize(&a, &mut s).unwrap().new_inputs, 1);
        assert_eq!(db.count("inputs"), 2);
        assert_eq!(s.cached(&old_binding, ENDPOINT, 1).unwrap().unwrap(), page);
    }
}

fn reserved_marker(payload: &str) -> String {
    format!(
        r#"{{"$serde_json::private::RawValue":{}}}"#,
        serde_json::to_string(payload).unwrap()
    )
}
fn wrapped_duplicate_payload() -> &'static str {
    r#"{"description":"\u0073ynthetic-secret-token","description":"safe"}"#
}
#[test]
fn reserved_marker_nested_duplicate_cannot_hide_credential() {
    assert_duplicate_page_rejected(&format!(
        r#""metadata":{}"#,
        reserved_marker(wrapped_duplicate_payload())
    ));
}
#[test]
fn reserved_marker_top_level_duplicate_cannot_hide_credential() {
    let ordinary = row(1, "one").to_string();
    let wrapped = format!(
        r#"{},"description":"\u0073ynthetic-secret-token","description":"safe"}}"#,
        &ordinary[..ordinary.len() - 1]
    );
    assert_raw_page_rejected(&reserved_marker(&wrapped));
}
#[test]
fn reserved_marker_escaped_equivalent_key_cannot_reparse() {
    let marker = reserved_marker(wrapped_duplicate_payload()).replace("RawValue", r"Raw\u0056alue");
    assert_duplicate_page_rejected(&format!(r#""metadata":{marker}"#));
}
#[test]
fn reserved_marker_in_nested_array_cannot_hide_overwritten_object() {
    let payload = r#"{"description":{"nested":"\u0073ynthetic-secret-token"},"description":{"nested":"safe"}}"#;
    assert_duplicate_page_rejected(&format!(
        r#""metadata":[{{"nested":{}}}]"#,
        reserved_marker(payload)
    ));
}
#[test]
fn reserved_marker_without_credential_cannot_change_json_semantics() {
    // Even a benign marker would turn an ordinary JSON object containing a
    // string into a different Value shape; reject this interpretation boundary.
    assert_duplicate_page_rejected(&format!(
        r#""metadata":{}"#,
        reserved_marker(r#"{"note":"safe"}"#)
    ));
}
#[test]
fn ordinary_json_looking_strings_are_preserved_as_data() {
    for inner in [
        r#"{"description":"safe","description":"second"}"#,
        r#"{"$serde_json::private::RawValue":"{\"note\":\"safe\"}"}"#,
    ] {
        let mut value = row(1, "one");
        value["metadata"] = json!(inner);
        let exact = value.to_string();
        let mut step = response(1, vec![], false, None);
        step.response.as_mut().unwrap().body = format!("[{exact}]").into_bytes();
        let db = Db::new();
        let (a, _) = adapter(vec![step]);
        let mut s = db.open();
        assert_eq!(synchronize(&a, &mut s).unwrap().new_inputs, 1);
        let input = s.inputs(&a).unwrap().remove(0);
        assert_eq!(input.raw_json, exact);
        assert_eq!(
            serde_json::from_str::<Value>(&input.raw_json).unwrap()["metadata"].as_str(),
            Some(inner)
        );
    }
}
