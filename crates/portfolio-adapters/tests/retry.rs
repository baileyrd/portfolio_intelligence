//! M2.3 synthetic fixtures: rate limits, server/transport failures, access loss
//! and cancellation have bounded request counts, keep checkpoints and evidence,
//! report partial/stale status explicitly, and never echo the credential.
use portfolio_adapters::{github::*, sync::SyncSqliteStore};
use portfolio_app::{github::GitHubMetadataPort, sync::*};
use portfolio_domain::source::*;
use serde_json::{json, Value};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::PathBuf,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

const TOKEN: &str = "synthetic-retry-secret";
const ACME: &str = "/orgs/acme/repos";
const BETA: &str = "/orgs/beta/repos";
const ROUTE: &str = "/repos/acme/one";
const NOW_EPOCH: u64 = 1_000;

#[derive(Clone, Default)]
struct World {
    grant: Rc<Cell<u32>>,
    requests: Rc<RefCell<Vec<String>>>,
    waits: Rc<RefCell<Vec<Duration>>>,
    cancelled: Rc<Cell<bool>>,
    /// Applied when the pacer is asked to wait.
    on_wait: Rc<Cell<OnWait>>,
}
#[derive(Clone, Copy, Default)]
enum OnWait {
    #[default]
    Sleep,
    Cancel,
    Revoke,
}
type Reply = Result<MetadataResponse, TransportError>;
struct Transport {
    world: World,
    replies: RefCell<VecDeque<(&'static str, Reply)>>,
}
impl GitHubTransport for Transport {
    fn get(&self, r: &MetadataRequest, c: &GitHubCredential) -> Reply {
        assert_eq!(c.bearer(), TOKEN);
        self.world.requests.borrow_mut().push(r.url().into());
        let (path, reply) = self
            .replies
            .borrow_mut()
            .pop_front()
            .expect("unexpected request");
        assert!(r
            .url()
            .starts_with(&format!("https://api.github.com{path}")));
        reply
    }
}
impl GitHubAccess for World {
    fn revision(&self, _: &SourceScope) -> Option<String> {
        (self.grant.get() > 0).then(|| self.grant.get().to_string())
    }
}
impl GitHubPacer for World {
    fn epoch_seconds(&self) -> u64 {
        NOW_EPOCH
    }
    fn cancelled(&self) -> bool {
        self.cancelled.get()
    }
    fn wait(&self, delay: Duration) -> bool {
        self.waits.borrow_mut().push(delay);
        match self.on_wait.get() {
            OnWait::Sleep => true,
            OnWait::Cancel => {
                self.cancelled.set(true);
                false
            }
            OnWait::Revoke => {
                self.grant.set(self.grant.get() + 1);
                true
            }
        }
    }
}
struct Clock;
impl GitHubClock for Clock {
    fn now(&self) -> String {
        "2026-11-10T13:00:00Z".into()
    }
}
type Adapter = GitHubAdapter<Transport, World, Clock, World>;

fn policy() -> GitHubPolicy {
    GitHubPolicy {
        scope: SourceScope {
            source: SourceKind::GitHub,
            id: "synthetic-retry-scope".into(),
        },
        organizations: BTreeSet::from(["acme".into(), "beta".into()]),
        public_users: BTreeSet::new(),
        allowed_owners: BTreeSet::from(["acme".into(), "beta".into()]),
        repository_ids: BTreeSet::from([1, 2, 3]),
        repositories: BTreeMap::from([("acme/one".into(), 1)]),
    }
}
/// Four attempts, 1s base backoff, 60s per wait, 120s per request.
fn retry() -> RetryPolicy {
    let s = Duration::from_secs;
    RetryPolicy::new(4, s(1), s(60), s(120)).unwrap()
}
fn adapter(world: &World, replies: Vec<(&'static str, Reply)>) -> Adapter {
    world.grant.set(1);
    GitHubAdapter::new(
        policy(),
        GitHubCredential::new(TOKEN.into()).unwrap(),
        Transport {
            world: world.clone(),
            replies: RefCell::new(replies.into()),
        },
        world.clone(),
        Clock,
        retry(),
        world.clone(),
    )
    .unwrap()
}

fn row(id: u64, owner: &str) -> Value {
    json!({"id":id,"owner":{"login":owner},"name":format!("r{id}"),"private":true,"archived":false,"fork":false})
}
fn ok(body: Value) -> Reply {
    Ok(MetadataResponse {
        etag: None,
        status: 200,
        body: serde_json::to_vec(&body).unwrap(),
        link: None,
        rate: RateHeaders::default(),
    })
}
fn status(code: u16, rate: RateHeaders) -> Reply {
    Ok(MetadataResponse {
        etag: None,
        status: code,
        body: br#"{"message":"synthetic"}"#.to_vec(),
        link: None,
        rate,
    })
}
fn plain(code: u16) -> Reply {
    status(code, RateHeaders::default())
}
fn retry_after(seconds: &str) -> RateHeaders {
    RateHeaders {
        retry_after: Some(seconds.into()),
        ..RateHeaders::default()
    }
}
fn exhausted(reset: u64) -> RateHeaders {
    RateHeaders {
        retry_after: None,
        remaining: Some("0".into()),
        reset: Some(reset.to_string()),
    }
}
/// A complete, successful pass over all three endpoints.
fn full_pass() -> Vec<(&'static str, Reply)> {
    vec![
        (ACME, ok(json!([row(1, "acme")]))),
        (BETA, ok(json!([row(2, "beta")]))),
        (ROUTE, ok(row(1, "acme"))),
    ]
}

struct Db(PathBuf);
impl Db {
    fn new() -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        Self(std::env::temp_dir().join(format!(
            "portfolio-retry-{}-{}.sqlite",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        )))
    }
    fn open(&self) -> SyncSqliteStore {
        SyncSqliteStore::open(&self.0).unwrap()
    }
}
impl Drop for Db {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn statuses(progress: &SyncProgress) -> Vec<(&str, EndpointStatus)> {
    progress
        .endpoints
        .iter()
        .map(|e| (e.endpoint.as_str(), e.status))
        .collect()
}
fn no_secret(text: impl std::fmt::Debug) {
    assert!(!format!("{text:?}").contains(TOKEN));
}

#[test]
fn rate_limit_waits_for_retry_after_or_reset_then_completes() {
    let world = World::default();
    let a = adapter(
        &world,
        vec![
            (ACME, status(429, retry_after("7"))),
            (ACME, ok(json!([row(1, "acme")]))),
            (BETA, status(403, exhausted(NOW_EPOCH + 30))),
            (BETA, ok(json!([row(2, "beta")]))),
            (ROUTE, ok(row(1, "acme"))),
        ],
    );
    let progress = synchronize(&a, &mut Db::new().open()).unwrap();
    assert!(progress.is_complete());
    assert_eq!(progress.committed_pages, 3);
    assert_eq!(
        *world.waits.borrow(),
        [Duration::from_secs(7), Duration::from_secs(30)]
    );
    assert_eq!(world.requests.borrow().len(), 5);
}

#[test]
fn rate_limit_beyond_bound_halts_run_and_keeps_checkpoint() {
    let db = Db::new();
    let world = World::default();
    let a = adapter(&world, full_pass());
    synchronize(&a, &mut db.open()).unwrap();
    let binding = a.binding().unwrap();
    let before = db.open().checkpoint(&binding, ACME).unwrap();
    let a = adapter(
        &world,
        vec![(ACME, status(403, exhausted(NOW_EPOCH + 3600)))],
    );
    world.requests.borrow_mut().clear();
    let mut store = db.open();
    let progress = synchronize(&a, &mut store).unwrap();
    // One request, no wait: the reset is past the 60s per-wait bound.
    assert_eq!(world.requests.borrow().len(), 1);
    assert!(world.waits.borrow().is_empty());
    assert!(!progress.is_complete());
    assert_eq!(
        statuses(&progress),
        [
            (ACME, EndpointStatus::Stale(Interruption::RateLimited)),
            (BETA, EndpointStatus::Skipped),
            (ROUTE, EndpointStatus::Skipped),
        ]
    );
    assert_eq!(store.checkpoint(&binding, ACME).unwrap(), before);
    // Prior evidence remains as history, not deleted by the stale run.
    assert_eq!(store.inputs(&a).unwrap().len(), 2);
}

#[test]
fn persistent_server_errors_stop_after_bounded_attempts() {
    for code in [500, 502, 503, 504] {
        let world = World::default();
        let mut replies: Vec<_> = (0..4).map(|_| (ACME, plain(code))).collect();
        replies.extend(full_pass().into_iter().skip(1));
        let a = adapter(&world, replies);
        let progress = synchronize(&a, &mut Db::new().open()).unwrap();
        let s = Duration::from_secs;
        assert_eq!(*world.waits.borrow(), [s(1), s(2), s(4)]);
        // Unavailability is per endpoint: the others still refresh.
        assert_eq!(
            statuses(&progress),
            [
                (ACME, EndpointStatus::Stale(Interruption::Unavailable)),
                (BETA, EndpointStatus::Complete),
                (ROUTE, EndpointStatus::Complete),
            ]
        );
        assert_eq!(world.requests.borrow().len(), 6);
    }
}

#[test]
fn timeouts_are_retried_and_hard_transport_failures_are_not() {
    let world = World::default();
    let mut replies = vec![(ACME, Err(TransportError::Transient))];
    replies.extend(full_pass());
    let progress = synchronize(&adapter(&world, replies), &mut Db::new().open()).unwrap();
    assert!(progress.is_complete());
    assert_eq!(*world.waits.borrow(), [Duration::from_secs(1)]);

    let world = World::default();
    let mut replies = vec![(ACME, Err(TransportError::Failed))];
    replies.extend(full_pass().into_iter().skip(1));
    let progress = synchronize(&adapter(&world, replies), &mut Db::new().open()).unwrap();
    assert!(world.waits.borrow().is_empty());
    assert_eq!(
        progress.endpoints[0].status,
        EndpointStatus::Stale(Interruption::Unavailable)
    );
    assert_eq!(world.requests.borrow().len(), 3);
}

#[test]
fn lost_scope_or_repository_is_stale_not_deleted_and_never_retried() {
    let db = Db::new();
    let world = World::default();
    synchronize(&adapter(&world, full_pass()), &mut db.open()).unwrap();
    for code in [403, 404, 301] {
        world.requests.borrow_mut().clear();
        let a = adapter(
            &world,
            vec![
                (ACME, ok(json!([row(1, "acme")]))),
                (BETA, plain(code)),
                (ROUTE, plain(code)),
            ],
        );
        let mut store = db.open();
        let progress = synchronize(&a, &mut store).unwrap();
        assert_eq!(world.requests.borrow().len(), 3);
        assert!(world.waits.borrow().is_empty());
        assert_eq!(
            statuses(&progress),
            [
                (ACME, EndpointStatus::Complete),
                (BETA, EndpointStatus::Stale(Interruption::Inaccessible)),
                (ROUTE, EndpointStatus::Stale(Interruption::Inaccessible)),
            ]
        );
        // beta's repository 2 is still in history; no deletion was inferred.
        assert!(store.inputs(&a).unwrap().iter().any(|r| r.id == 2));
    }
}

#[test]
fn credential_rejection_aborts_without_retry() {
    let world = World::default();
    let a = adapter(&world, vec![(ACME, plain(401))]);
    assert_eq!(
        synchronize(&a, &mut Db::new().open()).unwrap_err(),
        SourceReadError::Unauthorized
    );
    assert_eq!(world.requests.borrow().len(), 1);
}

#[test]
fn grant_change_during_backoff_stops_before_the_next_request() {
    let world = World::default();
    let a = adapter(&world, vec![(ACME, plain(503))]);
    world.on_wait.set(OnWait::Revoke);
    let db = Db::new();
    assert_eq!(
        synchronize(&a, &mut db.open()).unwrap_err(),
        SourceReadError::Unauthorized
    );
    assert_eq!(world.requests.borrow().len(), 1);
}

#[test]
fn cancellation_before_during_or_inside_a_request_halts_the_run() {
    let halted = |progress: &SyncProgress| {
        assert_eq!(
            statuses(progress),
            [
                (ACME, EndpointStatus::Stale(Interruption::Cancelled)),
                (BETA, EndpointStatus::Skipped),
                (ROUTE, EndpointStatus::Skipped),
            ]
        );
    };
    // Before any request.
    let world = World::default();
    let a = adapter(&world, vec![]);
    world.cancelled.set(true);
    halted(&synchronize(&a, &mut Db::new().open()).unwrap());
    assert!(world.requests.borrow().is_empty());
    // While waiting out a rate limit.
    let world = World::default();
    let a = adapter(&world, vec![(ACME, status(429, retry_after("5")))]);
    world.on_wait.set(OnWait::Cancel);
    halted(&synchronize(&a, &mut Db::new().open()).unwrap());
    assert_eq!(world.requests.borrow().len(), 1);
    // Inside the transport.
    let world = World::default();
    let a = adapter(&world, vec![(ACME, Err(TransportError::Cancelled))]);
    halted(&synchronize(&a, &mut Db::new().open()).unwrap());
    assert_eq!(world.requests.borrow().len(), 1);
}

#[test]
fn resumed_run_continues_from_the_preserved_checkpoint() {
    let db = Db::new();
    let world = World::default();
    let next = format!("<https://api.github.com{ACME}?per_page=100&page=2>; rel=\"next\"");
    let mut first = ok(json!([row(1, "acme")])).unwrap();
    first.link = Some(next);
    let a = adapter(
        &world,
        vec![(ACME, Ok(first)), (ACME, status(429, retry_after("3600")))],
    );
    let progress = synchronize(&a, &mut db.open()).unwrap();
    assert_eq!(progress.committed_pages, 1);
    assert!(!progress.is_complete());
    let a = adapter(
        &world,
        vec![
            (ACME, ok(json!([row(3, "acme")]))),
            (BETA, ok(json!([row(2, "beta")]))),
            (ROUTE, ok(row(1, "acme"))),
        ],
    );
    world.requests.borrow_mut().clear();
    assert!(synchronize(&a, &mut db.open()).unwrap().is_complete());
    assert!(world.requests.borrow()[0].ends_with("page=2"));
}

#[test]
fn malformed_or_secret_bearing_rate_headers_stop_without_echo() {
    for rate in [
        retry_after("Wed, 21 Oct 2026 07:28:00 GMT"),
        retry_after(TOKEN),
        RateHeaders {
            remaining: Some("0".into()),
            reset: Some(format!("{TOKEN}1")),
            retry_after: None,
        },
    ] {
        let world = World::default();
        let a = adapter(&world, vec![(ACME, status(429, rate))]);
        let progress = synchronize(&a, &mut Db::new().open()).unwrap();
        assert!(world.waits.borrow().is_empty());
        assert_eq!(
            progress.endpoints[0].status,
            EndpointStatus::Stale(Interruption::RateLimited)
        );
        no_secret(&progress);
    }
    no_secret(retry());
}

#[test]
fn discovery_retries_rate_limits_and_never_reports_them_as_missing() {
    let world = World::default();
    let a = adapter(
        &world,
        vec![
            (ACME, status(429, retry_after("2"))),
            (ACME, ok(json!([row(1, "acme")]))),
            (BETA, ok(json!([row(2, "beta")]))),
            (ROUTE, ok(row(1, "acme"))),
        ],
    );
    assert_eq!(a.discover().unwrap().repositories.len(), 2);
    // A rate-limited 403 used to look like access loss; it is now an error.
    let world = World::default();
    let a = adapter(
        &world,
        vec![(ACME, status(403, exhausted(NOW_EPOCH + 3600)))],
    );
    assert_eq!(a.discover(), Err(SourceReadError::Unavailable));
    assert_eq!(world.requests.borrow().len(), 1);
}
