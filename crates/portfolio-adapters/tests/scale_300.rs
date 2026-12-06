//! #1027 (M2.5): synthetic ~300-repository discovery harness. Measures requests,
//! bytes, committed pages, new analysis inputs and in-process elapsed time over a
//! deterministic fake GitHub (no network, no token), and checks that a repeat
//! sync does less work and that interruption, rate limit and access loss recover.
//! Set `PI_SCALE_REPORT=<path>` to write the JSON report (see docs/M2-SCALE-PILOT.md).
use portfolio_adapters::{github::*, sync::SyncSqliteStore};
use portfolio_app::sync::*;
use portfolio_domain::source::*;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet, VecDeque},
    rc::Rc,
    time::Instant,
};

const REPOS: u64 = 300;
const PAGE: u64 = 100;
const ENDPOINT: &str = "/orgs/acme/repos";
const NOW: &str = "2026-12-05T00:00:00Z";

#[derive(Clone)]
struct Grant(Rc<Cell<bool>>);
impl GitHubAccess for Grant {
    fn revision(&self, _: &SourceScope) -> Option<String> {
        self.0.get().then(|| "1".into())
    }
}
struct Clock;
impl GitHubClock for Clock {
    fn now(&self) -> String {
        NOW.into()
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
        false
    }
}
#[derive(Clone, Copy)]
enum Fault {
    Pass,
    Drop,
    RateLimit,
    Deny,
}
/// A fake organization endpoint: paged rows, per-page ETags, counters, faults.
#[derive(Clone, Default)]
struct Server {
    version: Rc<RefCell<BTreeMap<u64, u32>>>,
    faults: Rc<RefCell<VecDeque<Fault>>>,
    requests: Rc<Cell<u64>>,
    not_modified: Rc<Cell<u64>>,
    bytes: Rc<Cell<u64>>,
}
impl Server {
    fn row(id: u64, version: u32) -> Value {
        json!({"id":id,"owner":{"login":"acme"},"name":format!("repo-{id:03}-v{version}"),
            "private":id.is_multiple_of(3),"archived":id.is_multiple_of(17),"fork":id.is_multiple_of(11),
            "updated_at":"2026-12-01T00:00:00Z"})
    }
    fn page_of(id: u64) -> u64 {
        (id - 1) / PAGE + 1
    }
    fn bump(&self, id: u64) {
        *self.version.borrow_mut().entry(id).or_default() += 1;
    }
    fn etag(&self, page: u64) -> String {
        let v = self.version.borrow();
        let sum: u32 = (1..=REPOS)
            .filter(|id| Self::page_of(*id) == page)
            .map(|id| v.get(&id).copied().unwrap_or(0))
            .sum();
        format!("\"p{page}-{sum}\"")
    }
    fn reset_counters(&self) -> [u64; 3] {
        [
            self.requests.replace(0),
            self.not_modified.replace(0),
            self.bytes.replace(0),
        ]
    }
}
impl GitHubTransport for Server {
    fn get(
        &self,
        r: &MetadataRequest,
        _: &GitHubCredential,
    ) -> Result<MetadataResponse, TransportError> {
        self.requests.set(self.requests.get() + 1);
        let page: u64 = r.url().rsplit('=').next().unwrap().parse().unwrap();
        let fault = self.faults.borrow_mut().pop_front();
        let reply = |status: u16, rate: RateHeaders| MetadataResponse {
            status,
            body: br#"{"message":"synthetic"}"#.to_vec(),
            etag: None,
            link: None,
            rate,
        };
        match fault {
            Some(Fault::Drop) => return Err(TransportError::Failed),
            Some(Fault::RateLimit) => {
                let rate = RateHeaders {
                    retry_after: Some("3600".into()),
                    ..RateHeaders::default()
                };
                return Ok(reply(429, rate));
            }
            Some(Fault::Deny) => return Ok(reply(403, RateHeaders::default())),
            Some(Fault::Pass) | None => {}
        }
        let etag = self.etag(page);
        if r.if_none_match() == Some(etag.as_str()) {
            self.not_modified.set(self.not_modified.get() + 1);
            return Ok(MetadataResponse {
                status: 304,
                body: vec![],
                etag: None,
                link: None,
                rate: RateHeaders::default(),
            });
        }
        let v = self.version.borrow();
        let rows: Vec<Value> = ((page - 1) * PAGE + 1..=page * PAGE)
            .map(|id| Self::row(id, v.get(&id).copied().unwrap_or(0)))
            .collect();
        let body = serde_json::to_vec(&rows).unwrap();
        self.bytes.set(self.bytes.get() + body.len() as u64);
        Ok(MetadataResponse {
            status: 200,
            body,
            etag: Some(etag),
            link: (page * PAGE < REPOS).then(|| {
                format!(
                    "<https://api.github.com{ENDPOINT}?per_page=100&page={}>; rel=\"next\"",
                    page + 1
                )
            }),
            rate: RateHeaders::default(),
        })
    }
}
type Adapter = GitHubAdapter<Server, Grant, Clock, NoWait>;
fn adapter(server: &Server, grant: &Grant) -> Adapter {
    let policy = GitHubPolicy {
        scope: SourceScope {
            source: SourceKind::GitHub,
            id: "synthetic-300".into(),
        },
        organizations: BTreeSet::from(["acme".into()]),
        public_users: BTreeSet::new(),
        allowed_owners: BTreeSet::from(["acme".into()]),
        repository_ids: (1..=REPOS).collect(),
        repositories: BTreeMap::new(),
    };
    let zero = std::time::Duration::ZERO;
    GitHubAdapter::new(
        policy,
        GitHubCredential::new("synthetic-secret-token".into()).unwrap(),
        server.clone(),
        grant.clone(),
        Clock,
        RetryPolicy::new(1, zero, zero, zero).unwrap(),
        NoWait,
    )
    .unwrap()
}
struct Run {
    name: &'static str,
    requests: u64,
    not_modified: u64,
    bytes: u64,
    committed_pages: usize,
    new_inputs: usize,
    status: String,
    elapsed_us: u128,
}
impl Run {
    fn json(&self) -> Value {
        json!({"scenario":self.name,"requests":self.requests,"not_modified":self.not_modified,
            "body_bytes":self.bytes,"committed_pages":self.committed_pages,
            "new_inputs":self.new_inputs,"endpoint_status":self.status,"elapsed_us":self.elapsed_us})
    }
}
struct World {
    server: Server,
    grant: Grant,
    adapter: Adapter,
    store: SyncSqliteStore,
    path: std::path::PathBuf,
    runs: Vec<Run>,
}
impl World {
    fn new(tag: &str) -> Self {
        let server = Server::default();
        let grant = Grant(Rc::new(Cell::new(true)));
        let path =
            std::env::temp_dir().join(format!("pi-scale-{}-{tag}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Self {
            adapter: adapter(&server, &grant),
            store: SyncSqliteStore::open(&path).unwrap(),
            server,
            grant,
            path,
            runs: vec![],
        }
    }
    fn sync(&mut self, name: &'static str) -> &Run {
        self.server.reset_counters();
        let started = Instant::now();
        let progress = synchronize(&self.adapter, &mut self.store).unwrap();
        let elapsed_us = started.elapsed().as_micros();
        let [requests, not_modified, bytes] = self.server.reset_counters();
        let status = format!("{:?}", progress.endpoints[0].status);
        self.runs.push(Run {
            name,
            requests,
            not_modified,
            bytes,
            committed_pages: progress.committed_pages,
            new_inputs: progress.new_inputs,
            status,
            elapsed_us,
        });
        self.runs.last().unwrap()
    }
    fn inputs(&self) -> usize {
        self.store.inputs(&self.adapter).unwrap().len()
    }
    fn faults(&self, f: impl IntoIterator<Item = Fault>) {
        self.server.faults.borrow_mut().extend(f);
    }
}
impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}
fn hardware() -> Value {
    let cpu = std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|t| {
            t.lines()
                .find(|l| l.starts_with("model name"))
                .and_then(|l| l.split(':').nth(1).map(|s| s.trim().to_owned()))
        })
        .unwrap_or_else(|| "unknown".into());
    json!({"os":std::env::consts::OS,"arch":std::env::consts::ARCH,"cpu":cpu,
        "logical_cpus":std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0)})
}
fn dataset_digest() -> String {
    let mut h = Sha256::new();
    (1..=REPOS).for_each(|id| h.update(Server::row(id, 0).to_string()));
    format!("{:x}", h.finalize())
}

#[test]
fn three_hundred_repositories_repeat_sync_and_recovery() {
    // Cold, unchanged repeat, then one changed repository.
    let mut w = World::new("main");
    let cold = w.sync("cold_sync").new_inputs;
    assert_eq!(cold, 300);
    let repeat = w.sync("repeat_unchanged");
    assert_eq!(
        (repeat.requests, repeat.not_modified, repeat.bytes),
        (3, 3, 0)
    );
    assert_eq!(repeat.new_inputs, 0);
    w.server.bump(150);
    let one = w.sync("one_repository_changed");
    assert_eq!((one.requests, one.not_modified, one.new_inputs), (3, 2, 1));
    assert!(one.bytes > 0);
    assert_eq!(
        w.inputs(),
        301,
        "history kept; nothing deleted or rewritten"
    );
    let cold_bytes = w.runs[0].bytes;
    assert!(
        w.runs[2].bytes * 2 < cold_bytes,
        "changed page only, not all pages"
    );

    // Interrupted mid-run (page 2 dropped): resumes at page 2, no page 1 refetch.
    let mut w2 = World::new("drop");
    w2.faults([Fault::Pass, Fault::Drop]);
    let first = w2.sync("interrupted_at_page_2");
    assert_eq!(
        (first.requests, first.committed_pages, first.new_inputs),
        (2, 1, 100)
    );
    assert!(first.status.contains("Unavailable"));
    let resumed = w2.sync("restart_after_interruption");
    assert_eq!((resumed.requests, resumed.new_inputs), (2, 200));
    assert!(resumed.status.contains("Complete"));
    assert_eq!(w2.inputs(), 300);

    // Rate limit beyond the bounded wait: stale, evidence kept, later run completes.
    let mut w3 = World::new("rate");
    w3.sync("cold_before_rate_limit");
    w3.faults([Fault::RateLimit]);
    let limited = w3.sync("rate_limited");
    assert!(limited.status.contains("RateLimited"));
    assert_eq!(w3.inputs(), 300, "stale, not deleted");
    let after = w3.sync("after_rate_limit");
    assert!(after.status.contains("Complete"));
    assert_eq!(after.new_inputs, 0);

    // Access loss: 403 is stale/inaccessible, never an empty collection.
    w3.faults([Fault::Deny]);
    let denied = w3.sync("access_denied");
    assert!(denied.status.contains("Inaccessible"));
    assert_eq!(w3.inputs(), 300);

    // Grant revoked between runs: the whole run is refused, evidence unchanged.
    w3.grant.0.set(false);
    assert!(synchronize(&w3.adapter, &mut w3.store).is_err());
    assert_eq!(w3.runs.len(), 4);

    let report = json!({
        "schema":"portfolio-scale-pilot-synthetic-v1",
        "dataset":{"kind":"synthetic","repositories":REPOS,"page_size":PAGE,
            "rows_sha256":dataset_digest(),"transport":"in-process fake, no network"},
        "hardware":hardware(),
        "analyzer":{"crate":"portfolio-adapters","version":env!("CARGO_PKG_VERSION"),
            "scope":"metadata discovery only; no repository code analyzed"},
        "note":"elapsed_us is in-process processing and SQLite time, not network latency",
        "runs":w.runs.iter().chain(&w2.runs).chain(&w3.runs).map(Run::json).collect::<Vec<_>>(),
    });
    let text = serde_json::to_string_pretty(&report).unwrap();
    assert!(!text.contains("synthetic-secret-token"));
    match std::env::var("PI_SCALE_REPORT") {
        Ok(path) => std::fs::write(path, text + "\n").unwrap(),
        Err(_) => println!("{text}"),
    }
}
