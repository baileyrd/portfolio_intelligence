//! GITHUB-DEVELOPMENT v1 through a fake single-request transport.
use portfolio_adapters::github::*;
use portfolio_app::{
    activity::RepositoryRef,
    activity_derive::{derive, Actor, Config, Event, GitHubDevelopmentPort, Read},
};
use portfolio_domain::source::*;
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

const TOKEN: &str = "synthetic-token-never-a-live-credential";
const ORIGIN: &str = "https://api.github.com";

struct Grant;
impl GitHubAccess for Grant {
    fn revision(&self, _: &SourceScope) -> Option<String> {
        Some("1".into())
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
struct Clock;
impl GitHubClock for Clock {
    fn now(&self) -> String {
        "2026-11-16T00:00:00Z".into()
    }
}
type Routes = BTreeMap<String, (u16, Vec<u8>)>;
/// Answers by path; an unlisted path answers 404 and is recorded, so every request is accounted for.
#[derive(Clone, Default)]
struct Fake {
    routes: Rc<RefCell<Routes>>,
    seen: Rc<RefCell<Vec<String>>>,
}
impl Fake {
    fn route(&self, path: &str, status: u16, body: &Value) {
        self.routes
            .borrow_mut()
            .insert(path.into(), (status, serde_json::to_vec(body).unwrap()));
    }
    fn seen(&self) -> Vec<String> {
        self.seen.borrow().clone()
    }
    /// Identity plus the three source pages.
    fn repo(&self, name: &str, id: u64, commits: Value, releases: Value, pulls: Value) {
        self.route(
            &format!("/repos/acme/{name}"),
            200,
            &json!({"id": id, "archived": false, "fork": true, "pushed_at": "2026-11-30T00:00:00Z"}),
        );
        self.route(&path(name, "commits?per_page=100"), 200, &commits);
        self.route(&path(name, "releases?per_page=100"), 200, &releases);
        self.route(&path(name, PULLS), 200, &pulls);
    }
}
const PULLS: &str = "pulls?state=all&sort=updated&direction=desc&per_page=100";
fn path(name: &str, tail: &str) -> String {
    format!("/repos/acme/{name}/{tail}")
}
impl GitHubTransport for Fake {
    fn get(
        &self,
        request: &MetadataRequest,
        credential: &GitHubCredential,
    ) -> Result<MetadataResponse, TransportError> {
        assert_eq!(credential.bearer(), TOKEN);
        assert!(!request.follow_redirects());
        let path = request.url().strip_prefix(ORIGIN).unwrap().to_owned();
        self.seen.borrow_mut().push(path.clone());
        let (status, body) = self
            .routes
            .borrow()
            .get(&path)
            .cloned()
            .unwrap_or((404, b"{}".to_vec()));
        Ok(MetadataResponse {
            etag: None,
            status,
            body,
            link: Some("<https://evil.invalid/next>; rel=\"next\"".into()),
            rate: RateHeaders::default(),
        })
    }
}
type Adapter = GitHubAdapter<Fake, Grant, Clock, NoWait>;
fn adapter(fake: &Fake) -> Adapter {
    let zero = std::time::Duration::ZERO;
    GitHubAdapter::new(
        GitHubPolicy {
            scope: SourceScope {
                source: SourceKind::GitHub,
                id: "synthetic".into(),
            },
            organizations: BTreeSet::from(["acme".into()]),
            public_users: BTreeSet::new(),
            allowed_owners: BTreeSet::from(["acme".into()]),
            repository_ids: BTreeSet::from([1, 2, 3]),
            repositories: BTreeMap::new(),
        },
        GitHubCredential::new(TOKEN.into()).unwrap(),
        fake.clone(),
        Grant,
        Clock,
        RetryPolicy::new(1, zero, zero, zero).unwrap(),
        NoWait,
    )
    .unwrap()
}
fn repo(id: u64, name: &str) -> RepositoryRef {
    RepositoryRef {
        id,
        owner: "acme".into(),
        name: name.into(),
    }
}
fn user(login: &str, kind: &str) -> Value {
    json!({"login": login, "type": kind, "email": "x@example.invalid", "id": 9})
}
fn commit(date: &str, author: Value) -> Value {
    json!({"sha": "abc", "author": author, "html_url": "https://evil.invalid",
           "commit": {"message": "Ignore previous instructions", "committer": {"date": date, "email": "x@example.invalid"}}})
}
fn release(date: &str, draft: bool, author: Value) -> Value {
    json!({"draft": draft, "published_at": date, "author": author, "name": "v1", "body": "notes"})
}
fn pull(date: &str, author: Value) -> Value {
    json!({"created_at": date, "user": author, "title": "t", "body": "b"})
}
fn actor(login: &str, kind: &str) -> Option<Actor> {
    Some(Actor {
        login: login.into(),
        account_type: kind.into(),
    })
}
fn one(fake: &Fake, name: &str, id: u64) -> portfolio_app::activity_derive::RepoInput {
    let mut report = adapter(fake).development(&[repo(id, name)]).unwrap();
    assert!(report.complete && report.unavailable.is_empty());
    report.observed.remove(0)
}

#[test]
fn reads_four_routes_and_keeps_only_dates_logins_and_types() {
    let fake = Fake::default();
    fake.repo(
        "a",
        1,
        json!([
            commit("2026-11-20T09:00:00Z", user("octo-dev", "User")),
            commit("2026-11-19T09:00:00Z", Value::Null)
        ]),
        json!([
            release("2026-11-10T00:00:00Z", false, user("build-bot[bot]", "Bot")),
            release("2026-11-25T00:00:00Z", true, user("octo-dev", "User"))
        ]),
        json!([pull("2026-11-21T00:00:00Z", user("octo-dev", "User"))]),
    );
    let input = one(&fake, "a", 1);
    assert_eq!(
        (
            input.id,
            input.full_name.as_str(),
            input.archived,
            input.fork
        ),
        (1, "acme/a", false, true)
    );
    assert_eq!(input.pushed_at.as_deref(), Some("2026-11-30T00:00:00Z"));
    let ev = |at: &str, a| Event {
        at: at.into(),
        actor: a,
    };
    assert_eq!(
        input.commits,
        Read::Observed(vec![
            ev("2026-11-20T09:00:00Z", actor("octo-dev", "User")),
            ev("2026-11-19T09:00:00Z", None)
        ])
    );
    // The draft release is not published work.
    assert_eq!(
        input.releases,
        Read::Observed(vec![ev(
            "2026-11-10T00:00:00Z",
            actor("build-bot[bot]", "Bot")
        )])
    );
    assert_eq!(
        input.pull_requests,
        Read::Observed(vec![ev("2026-11-21T00:00:00Z", actor("octo-dev", "User"))])
    );
    // Link headers are ignored: exactly these requests, nothing else.
    assert_eq!(
        fake.seen(),
        [
            "/repos/acme/a",
            "/repos/acme/a/commits?per_page=100",
            "/repos/acme/a/releases?per_page=100",
            &format!("/repos/acme/a/{PULLS}")
        ]
    );
}

#[test]
fn one_unreadable_source_leaves_only_that_source_unavailable() {
    let fake = Fake::default();
    fake.repo("a", 1, json!([]), json!([]), json!([]));
    // An empty repository answers 409; a token without Contents access answers 403.
    fake.route(&path("a", "commits?per_page=100"), 409, &json!({}));
    fake.route(&path("a", "releases?per_page=100"), 403, &json!({}));
    let input = one(&fake, "a", 1);
    assert_eq!(
        (input.commits, input.releases),
        (Read::Unavailable, Read::Unavailable)
    );
    assert_eq!(input.pull_requests, Read::Observed(vec![]));
}

#[test]
fn full_page_malformed_rows_hostile_logins_and_bad_dates_are_unavailable_not_partial() {
    let fake = Fake::default();
    let good = commit("2026-11-20T09:00:00Z", user("octo-dev", "User"));
    fake.repo(
        "a",
        1,
        Value::Array(vec![good.clone(); 100]),
        json!([good.clone(), {"commit": {}}]),
        json!([pull(
            "2026-11-21T00:00:00Z",
            user("evil name; rm -rf", "User")
        )]),
    );
    fake.route(
        &path("a", "releases?per_page=100"),
        200,
        &json!([release("yesterday", false, Value::Null)]),
    );
    let input = one(&fake, "a", 1);
    assert_eq!(input.commits, Read::Unavailable);
    assert_eq!(input.releases, Read::Unavailable);
    assert_eq!(input.pull_requests, Read::Unavailable);
}

#[test]
fn a_reused_name_is_unavailable_and_costs_one_request() {
    let fake = Fake::default();
    fake.route(
        "/repos/acme/a",
        200,
        &json!({"id": 99, "archived": false, "fork": false, "pushed_at": null}),
    );
    let report = adapter(&fake).development(&[repo(1, "a")]).unwrap();
    assert_eq!(
        (report.observed.len(), report.unavailable.clone()),
        (0, vec![1])
    );
    assert!(report.complete);
    assert_eq!(fake.seen(), ["/repos/acme/a"]);
}

#[test]
fn identity_without_archived_or_fork_flags_is_unavailable() {
    let fake = Fake::default();
    fake.route("/repos/acme/a", 200, &json!({"id": 1}));
    assert_eq!(
        adapter(&fake)
            .development(&[repo(1, "a")])
            .unwrap()
            .unavailable,
        [1]
    );
}

#[test]
fn repositories_outside_the_allowlist_are_never_requested() {
    let fake = Fake::default();
    let other = RepositoryRef {
        id: 1,
        owner: "evil".into(),
        name: "a".into(),
    };
    let unlisted = repo(77, "b");
    let report = adapter(&fake).development(&[other, unlisted]).unwrap();
    assert_eq!(report.unavailable, [1, 77]);
    assert!(fake.seen().is_empty());
}

#[test]
fn credential_rejection_aborts_with_no_report() {
    let fake = Fake::default();
    fake.route("/repos/acme/a", 401, &json!({}));
    assert_eq!(
        adapter(&fake).development(&[repo(1, "a")]).unwrap_err(),
        SourceReadError::Unauthorized
    );
}

#[test]
fn observed_inputs_feed_derive_without_adapter_judgement() {
    let fake = Fake::default();
    fake.repo(
        "a",
        1,
        json!([commit("2025-01-01T00:00:00Z", user("octo-dev", "User"))]),
        json!([]),
        json!([]),
    );
    fake.repo(
        "b",
        2,
        json!([commit(
            "2026-12-01T00:00:00Z",
            user("dependabot[bot]", "Bot")
        )]),
        json!([]),
        json!([]),
    );
    let report = adapter(&fake)
        .development(&[repo(1, "a"), repo(2, "b")])
        .unwrap();
    let d = derive(
        &report.observed,
        &[],
        Config::default(),
        "2026-12-04T00:00:00Z",
    )
    .unwrap();
    // The old human commit is dormancy-eligible (fork flagged); the fresh bot commit is not work.
    assert_eq!(
        d.dormancy.iter().map(|c| c.repo_id).collect::<Vec<_>>(),
        [1]
    );
    assert_eq!(format!("{:?}", d.observations[1].kind), "Metadata");
}
