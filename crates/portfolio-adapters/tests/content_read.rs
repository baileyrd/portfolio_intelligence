//! Content reads (C0-C3) against a scripted transport: request sequence, identity fence,
//! and each outcome of CONTENT-READS.md. No network.
use base64_shim::b64;
use portfolio_adapters::github::*;
use portfolio_app::content::{
    extract_repository, ContentRead, ContentReadPort, DirEntry, EntryKind, Limits, ListOutcome,
    ListRequest, TreeListPort,
};
use portfolio_domain::{
    content::{ContentOutcome, GapKind},
    source::*,
};
use serde_json::{json, Value};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

const TOKEN: &str = "synthetic-secret-token";
const COMMIT: &str = "cccccccccccccccccccccccccccccccccccccccc";
const ROOT: &str = "dddddddddddddddddddddddddddddddddddddddd";
const DOCS: &str = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const DOC: &str = "## Capabilities\n- `docs.read`: reads docs\n";
const DOC_ID: &str = "59d9904309834043e67dd7b3346cb8c84d7e5649";
const REPO: &str = "/repos/acme/tool";

mod base64_shim {
    /// Test-side encoder, independent of the adapter's decoder.
    pub fn b64(data: &[u8]) -> String {
        const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for c in data.chunks(3) {
            let n = c.iter().fold(0u32, |a, b| a << 8 | u32::from(*b)) << (8 * (3 - c.len()));
            for i in 0..=c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            }
            out.extend(std::iter::repeat_n('=', 3 - c.len()));
        }
        out
    }
}

#[derive(Clone)]
struct Access(Rc<Cell<u8>>);
impl GitHubAccess for Access {
    fn revision(&self, _: &SourceScope) -> Option<String> {
        Some(self.0.get().to_string())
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
type Reply = (u16, Vec<u8>);
#[derive(Clone)]
struct Fake {
    routes: Rc<RefCell<BTreeMap<String, Vec<Reply>>>>,
    seen: Rc<RefCell<Vec<String>>>,
    revoke_after: Rc<RefCell<Option<String>>>,
    access: Access,
}
impl GitHubTransport for Fake {
    fn get(
        &self,
        request: &MetadataRequest,
        _: &GitHubCredential,
    ) -> Result<MetadataResponse, TransportError> {
        let path = request
            .url()
            .strip_prefix("https://api.github.com")
            .unwrap()
            .to_owned();
        self.seen.borrow_mut().push(path.clone());
        let mut routes = self.routes.borrow_mut();
        let replies = routes
            .get_mut(&path)
            .unwrap_or_else(|| panic!("unscripted request {path}"));
        let (status, body) = if replies.len() > 1 {
            replies.remove(0)
        } else {
            replies[0].clone()
        };
        if self.revoke_after.borrow().as_deref() == Some(path.as_str()) {
            self.access.0.set(9);
        }
        Ok(MetadataResponse {
            etag: None,
            status,
            body,
            link: None,
            rate: RateHeaders::default(),
        })
    }
}

fn ok(v: Value) -> Reply {
    (200, serde_json::to_vec(&v).unwrap())
}
fn meta(id: u64, owner: &str) -> Reply {
    ok(json!({"id": id, "owner": {"login": owner}, "name": "tool"}))
}
fn commit() -> Reply {
    ok(json!({"sha": COMMIT, "tree": {"sha": ROOT}}))
}
fn tree(sha: &str, entries: Vec<Value>) -> Reply {
    ok(json!({"sha": sha, "truncated": false, "tree": entries}))
}
fn entry(name: &str, mode: &str, kind: &str, sha: &str, size: Option<u64>) -> Value {
    let mut e = json!({"path": name, "mode": mode, "type": kind, "sha": sha});
    if let Some(s) = size {
        e["size"] = json!(s);
    }
    e
}
fn blob(sha: &str, text: &[u8], declared: u64) -> Reply {
    ok(json!({"sha": sha, "encoding": "base64", "size": declared, "content": b64(text)}))
}
/// The happy world: docs/ARCH.md = DOC at DOC_ID.
fn world() -> Vec<(String, Vec<Reply>)> {
    let size = DOC.len() as u64;
    vec![
        (REPO.into(), vec![meta(7, "Acme")]),
        (format!("{REPO}/git/commits/{COMMIT}"), vec![commit()]),
        (
            format!("{REPO}/git/trees/{ROOT}"),
            vec![tree(
                ROOT,
                vec![entry("docs", "040000", "tree", DOCS, None)],
            )],
        ),
        (
            format!("{REPO}/git/trees/{DOCS}"),
            vec![tree(
                DOCS,
                vec![entry("ARCH.md", "100644", "blob", DOC_ID, Some(size))],
            )],
        ),
        (
            format!("{REPO}/git/blobs/{DOC_ID}"),
            vec![blob(DOC_ID, DOC.as_bytes(), size)],
        ),
    ]
}
fn setup(
    overrides: Vec<(String, Vec<Reply>)>,
) -> (GitHubAdapter<Fake, Access, Clock, NoWait>, Fake) {
    let mut routes: BTreeMap<String, Vec<Reply>> = world().into_iter().collect();
    routes.extend(overrides);
    let access = Access(Rc::new(Cell::new(1)));
    let fake = Fake {
        routes: Rc::new(RefCell::new(routes)),
        seen: Rc::default(),
        revoke_after: Rc::default(),
        access: access.clone(),
    };
    let zero = std::time::Duration::ZERO;
    let adapter = GitHubAdapter::new(
        GitHubPolicy {
            scope: scope(),
            organizations: BTreeSet::new(),
            public_users: BTreeSet::new(),
            allowed_owners: BTreeSet::from(["acme".into()]),
            repository_ids: BTreeSet::from([7]),
            repositories: BTreeMap::from([("acme/tool".into(), 7)]),
        },
        GitHubCredential::new(TOKEN.into()).unwrap(),
        fake.clone(),
        access,
        Clock,
        RetryPolicy::new(1, zero, zero, zero).unwrap(),
        NoWait,
    )
    .unwrap();
    (adapter, fake)
}
fn scope() -> SourceScope {
    SourceScope {
        source: SourceKind::GitHub,
        id: "scope".into(),
    }
}
fn read_with(
    a: &GitHubAdapter<Fake, Access, Clock, NoWait>,
    repo: &str,
    commit: &str,
    path: &str,
    max: usize,
) -> Result<ContentOutcome, SourceReadError> {
    let scope = scope();
    a.read(&ContentRead {
        scope: &scope,
        repository_id: repo,
        commit,
        path,
        max_bytes: max,
    })
}
fn read(
    a: &GitHubAdapter<Fake, Access, Clock, NoWait>,
    path: &str,
) -> Result<ContentOutcome, SourceReadError> {
    read_with(a, "7", COMMIT, path, 4096)
}
fn paths(f: &Fake) -> Vec<String> {
    f.seen
        .borrow()
        .iter()
        .map(|p| p.strip_prefix(REPO).unwrap_or(p).to_owned())
        .collect()
}

#[test]
fn pinned_read_follows_exactly_the_documented_sequence() {
    let (a, f) = setup(vec![]);
    let Ok(ContentOutcome::Found { file }) = read(&a, "docs/ARCH.md") else {
        panic!("not found")
    };
    assert_eq!(
        (
            file.text.as_str(),
            file.blob_id.as_str(),
            file.commit.as_str()
        ),
        (DOC, DOC_ID, COMMIT)
    );
    assert_eq!(
        paths(&f),
        [
            "".to_string(),
            format!("/git/commits/{COMMIT}"),
            format!("/git/trees/{ROOT}"),
            format!("/git/trees/{DOCS}"),
            format!("/git/blobs/{DOC_ID}"),
            "".to_string()
        ]
    );
    let all = f.seen.borrow().join(" ");
    assert!(!all.contains("recursive") && !all.contains("/contents") && !all.contains("raw."));
}
#[test]
fn extraction_runs_over_the_adapter() {
    let (a, _) = setup(vec![]);
    let limits = Limits {
        max_files: 4,
        max_bytes_per_file: 4096,
    };
    let out = extract_repository(&a, &scope(), "7", COMMIT, &["docs/ARCH.md".into()], limits);
    assert_eq!(out.candidates.len(), 1);
    assert!(out.gaps.is_empty(), "{:?}", out.gaps);
}
#[test]
fn branch_resolves_to_a_full_commit_inside_the_fence() {
    let r = ok(json!({"ref": "refs/heads/main", "object": {"type": "commit", "sha": COMMIT}}));
    let (a, f) = setup(vec![(format!("{REPO}/git/ref/heads/main"), vec![r])]);
    assert_eq!(a.resolve_branch("7", "main"), Ok(COMMIT.to_string()));
    assert_eq!(
        paths(&f),
        ["".to_string(), "/git/ref/heads/main".into(), "".into()]
    );
}
#[test]
fn branch_must_be_an_exact_commit_ref() {
    for body in [
        json!({"ref": "refs/heads/main2", "object": {"type": "commit", "sha": COMMIT}}),
        json!({"ref": "refs/heads/main", "object": {"type": "tag", "sha": COMMIT}}),
        json!({"ref": "refs/heads/main", "object": {"type": "commit", "sha": "abc"}}),
        json!([{"ref": "refs/heads/main", "object": {"type": "commit", "sha": COMMIT}}]),
    ] {
        let (a, _) = setup(vec![(format!("{REPO}/git/ref/heads/main"), vec![ok(body)])]);
        assert_eq!(
            a.resolve_branch("7", "main"),
            Err(SourceReadError::Unavailable)
        );
    }
    let (a, f) = setup(vec![]);
    for bad in ["", "a/../b", "a b", "a?x=1", "%2e", "x//y"] {
        assert_eq!(
            a.resolve_branch("7", bad),
            Err(SourceReadError::Unauthorized),
            "{bad}"
        );
    }
    assert!(
        f.seen.borrow().is_empty(),
        "unsafe branch reached the network"
    );
}
#[test]
fn replaced_or_transferred_repository_is_denied_and_nothing_else_is_requested() {
    for m2 in [
        meta(8, "acme"),
        meta(7, "evil"),
        (404, b"{}".to_vec()),
        (403, b"{}".to_vec()),
    ] {
        let (a, f) = setup(vec![(REPO.into(), vec![m2])]);
        assert_eq!(read(&a, "docs/ARCH.md"), Err(SourceReadError::Unauthorized));
        assert_eq!(f.seen.borrow().len(), 1);
    }
}
#[test]
fn identity_change_during_acquisition_discards_the_result() {
    let (a, f) = setup(vec![(REPO.into(), vec![meta(7, "acme"), meta(9, "acme")])]);
    assert_eq!(read(&a, "docs/ARCH.md"), Err(SourceReadError::Unauthorized));
    assert_eq!(
        f.seen.borrow().len(),
        6,
        "the blob was fetched, then discarded by the final M2"
    );
}
#[test]
fn redirects_are_unavailable_not_followed() {
    let (a, f) = setup(vec![(REPO.into(), vec![(301, b"".to_vec())])]);
    assert_eq!(read(&a, "docs/ARCH.md"), Err(SourceReadError::Unavailable));
    assert_eq!(f.seen.borrow().len(), 1);
    let (a, _) = setup(vec![(
        format!("{REPO}/git/commits/{COMMIT}"),
        vec![(302, vec![])],
    )]);
    assert_eq!(read(&a, "docs/ARCH.md"), Err(SourceReadError::Unavailable));
}
#[test]
fn absent_paths_and_commits_are_missing() {
    let (a, _) = setup(vec![]);
    assert_eq!(read(&a, "docs/NOPE.md"), Ok(ContentOutcome::Missing));
    assert_eq!(read(&a, "nodir/ARCH.md"), Ok(ContentOutcome::Missing));
    let (a, _) = setup(vec![(
        format!("{REPO}/git/commits/{COMMIT}"),
        vec![(404, b"{}".to_vec())],
    )]);
    assert_eq!(read(&a, "docs/ARCH.md"), Ok(ContentOutcome::Missing));
}
#[test]
fn symlinks_submodules_and_directories_are_unsupported() {
    for (mode, kind) in [("120000", "blob"), ("160000", "commit"), ("040000", "tree")] {
        let t = tree(DOCS, vec![entry("ARCH.md", mode, kind, DOC_ID, Some(3))]);
        let (a, f) = setup(vec![(format!("{REPO}/git/trees/{DOCS}"), vec![t])]);
        assert_eq!(
            read(&a, "docs/ARCH.md"),
            Ok(ContentOutcome::Unsupported),
            "{mode}"
        );
        assert!(!f.seen.borrow().iter().any(|p| p.contains("/blobs/")));
    }
    // A symlink in the middle of the route is refused too, not dereferenced.
    let t = tree(ROOT, vec![entry("docs", "120000", "blob", DOCS, Some(4))]);
    let (a, _) = setup(vec![(format!("{REPO}/git/trees/{ROOT}"), vec![t])]);
    assert_eq!(read(&a, "docs/ARCH.md"), Ok(ContentOutcome::Unsupported));
}
#[test]
fn incomplete_or_ambiguous_trees_fail_closed() {
    let truncated = ok(json!({"sha": DOCS, "truncated": true, "tree": []}));
    let no_flag = ok(json!({"sha": DOCS, "tree": []}));
    let wrong_sha = ok(json!({"sha": ROOT, "truncated": false, "tree": []}));
    let dup = tree(
        DOCS,
        vec![
            entry("ARCH.md", "100644", "blob", DOC_ID, Some(3)),
            entry("ARCH.md", "100644", "blob", DOC_ID, Some(3)),
        ],
    );
    for t in [truncated, no_flag, wrong_sha, dup] {
        let (a, _) = setup(vec![(format!("{REPO}/git/trees/{DOCS}"), vec![t])]);
        assert_eq!(read(&a, "docs/ARCH.md"), Err(SourceReadError::Unavailable));
    }
}
#[test]
fn oversized_file_is_truncated_without_fetching_the_blob() {
    let (a, f) = setup(vec![]);
    assert_eq!(
        read_with(&a, "7", COMMIT, "docs/ARCH.md", 10),
        Ok(ContentOutcome::Truncated)
    );
    assert!(!f.seen.borrow().iter().any(|p| p.contains("/blobs/")));
}
#[test]
fn a_file_too_large_for_one_response_is_truncated_whatever_max_bytes_allows() {
    let t = tree(
        DOCS,
        vec![entry(
            "ARCH.md",
            "100644",
            "blob",
            DOC_ID,
            Some(700 * 1024 + 1),
        )],
    );
    let (a, f) = setup(vec![(format!("{REPO}/git/trees/{DOCS}"), vec![t])]);
    assert_eq!(
        read_with(&a, "7", COMMIT, "docs/ARCH.md", 4 << 20),
        Ok(ContentOutcome::Truncated)
    );
    assert!(!f.seen.borrow().iter().any(|p| p.contains("/blobs/")));
}
#[test]
fn blob_must_match_its_object_id_and_declared_size() {
    let size = DOC.len() as u64;
    let path = format!("{REPO}/git/blobs/{DOC_ID}");
    // Same length, different bytes: the Git object ID no longer matches.
    let swapped = blob(
        DOC_ID,
        DOC.replace("docs.read", "docs.evil").as_bytes(),
        size,
    );
    let (a, _) = setup(vec![(path.clone(), vec![swapped])]);
    assert_eq!(read(&a, "docs/ARCH.md"), Ok(ContentOutcome::HashMismatch));
    // Decoded length differs from the declared size.
    let (a, _) = setup(vec![(path.clone(), vec![blob(DOC_ID, b"short", size)])]);
    assert_eq!(read(&a, "docs/ARCH.md"), Ok(ContentOutcome::HashMismatch));
    // Wrong SHA echoed, blob size other than the tree's, wrong encoding, malformed base64.
    let wrong_sha = blob(ROOT, DOC.as_bytes(), size);
    let wrong_size = blob(DOC_ID, DOC.as_bytes(), size + 1);
    let utf8 = ok(json!({"sha": DOC_ID, "encoding": "utf-8", "size": size, "content": DOC}));
    let junk = ok(json!({"sha": DOC_ID, "encoding": "base64", "size": size, "content": "!!!"}));
    for bad in [wrong_sha, wrong_size, utf8, junk] {
        let (a, _) = setup(vec![(path.clone(), vec![bad])]);
        assert_eq!(read(&a, "docs/ARCH.md"), Ok(ContentOutcome::HashMismatch));
    }
}
#[test]
fn non_utf8_content_with_a_matching_object_id_is_unsupported() {
    // Git blob ID of the two bytes ff fe.
    let id = "46b134b197f35e75e0784bedbf94a8dd124693b1";
    let t = tree(DOCS, vec![entry("ARCH.md", "100644", "blob", id, Some(2))]);
    let (a, _) = setup(vec![
        (format!("{REPO}/git/trees/{DOCS}"), vec![t]),
        (
            format!("{REPO}/git/blobs/{id}"),
            vec![blob(id, &[0xff, 0xfe], 2)],
        ),
    ]);
    assert_eq!(read(&a, "docs/ARCH.md"), Ok(ContentOutcome::Unsupported));
}
#[test]
fn denial_and_rate_limit_statuses_are_not_empty_success() {
    for (status, want) in [
        (403, SourceReadError::Unauthorized),
        (500, SourceReadError::Unavailable),
        (304, SourceReadError::Unavailable),
    ] {
        let (a, _) = setup(vec![(
            format!("{REPO}/git/blobs/{DOC_ID}"),
            vec![(status, b"{}".to_vec())],
        )]);
        assert_eq!(read(&a, "docs/ARCH.md"), Err(want), "{status}");
    }
}
#[test]
fn grant_change_mid_read_stops_before_the_next_request() {
    let (a, f) = setup(vec![]);
    *f.revoke_after.borrow_mut() = Some(format!("{REPO}/git/trees/{ROOT}"));
    assert_eq!(read(&a, "docs/ARCH.md"), Err(SourceReadError::Unauthorized));
    assert_eq!(
        f.seen.borrow().len(),
        3,
        "no request after the grant changed"
    );
    // A read that starts after the change runs under the grant it finds, in full.
    *f.revoke_after.borrow_mut() = None;
    assert!(matches!(
        read(&a, "docs/ARCH.md"),
        Ok(ContentOutcome::Found { .. })
    ));
}
#[test]
fn unconfigured_requests_reach_no_network() {
    let (a, f) = setup(vec![]);
    let other = SourceScope {
        source: SourceKind::GitHub,
        id: "other".into(),
    };
    let r = |scope: &SourceScope, repo: &str, commit: &str| {
        a.read(&ContentRead {
            scope,
            repository_id: repo,
            commit,
            path: "docs/ARCH.md",
            max_bytes: 4096,
        })
    };
    assert_eq!(r(&other, "7", COMMIT), Err(SourceReadError::Unauthorized));
    assert_eq!(r(&scope(), "8", COMMIT), Err(SourceReadError::Unauthorized));
    assert_eq!(
        r(&scope(), "seven", COMMIT),
        Err(SourceReadError::Unauthorized)
    );
    assert_eq!(r(&scope(), "7", "main"), Err(SourceReadError::Unauthorized));
    assert_eq!(
        r(&scope(), "7", &COMMIT.to_uppercase()),
        Err(SourceReadError::Unauthorized)
    );
    for path in [
        "",
        "/docs/ARCH.md",
        "docs//ARCH.md",
        "docs/../ARCH.md",
        "docs/A B.md",
        "docs/a?x.md",
        "docs\\ARCH.md",
        "a/b/c/d/e/f/g/h/i.md",
    ] {
        assert_eq!(read(&a, path), Ok(ContentOutcome::Unsupported), "{path:?}");
    }
    assert!(f.seen.borrow().is_empty());
}
#[test]
fn ambiguous_or_secret_bearing_json_is_unavailable() {
    let dup = (200, br#"{"id":7,"id":8,"owner":{"login":"acme"}}"#.to_vec());
    let (a, _) = setup(vec![(REPO.into(), vec![dup])]);
    assert_eq!(read(&a, "docs/ARCH.md"), Err(SourceReadError::Unavailable));
    let echo = ok(json!({"id": 7, "owner": {"login": "acme"}, "note": TOKEN}));
    let (a, _) = setup(vec![(REPO.into(), vec![echo])]);
    assert_eq!(read(&a, "docs/ARCH.md"), Err(SourceReadError::Unavailable));
}
#[test]
fn gaps_map_from_adapter_outcomes() {
    let (a, _) = setup(vec![]);
    let limits = Limits {
        max_files: 4,
        max_bytes_per_file: 4096,
    };
    let out = extract_repository(&a, &scope(), "7", COMMIT, &["docs/NOPE.md".into()], limits);
    assert_eq!(out.gaps.len(), 1);
    assert_eq!(out.gaps[0].kind, GapKind::Missing);
}

fn list(
    a: &GitHubAdapter<Fake, Access, Clock, NoWait>,
    commit: &str,
    dir: &str,
) -> Result<ListOutcome, SourceReadError> {
    let scope = scope();
    a.list(&ListRequest {
        scope: &scope,
        repository_id: "7",
        commit,
        dir,
    })
}
fn names(out: Result<ListOutcome, SourceReadError>) -> Vec<(String, EntryKind)> {
    let Ok(ListOutcome::Entries(v)) = out else {
        panic!("not entries: {out:?}")
    };
    v.into_iter()
        .map(|DirEntry { name, kind }| (name, kind))
        .collect()
}

#[test]
fn listing_is_one_non_recursive_tree_per_level_inside_the_fence() {
    let (a, f) = setup(vec![]);
    assert_eq!(
        names(list(&a, COMMIT, "docs")),
        [(
            "ARCH.md".to_string(),
            EntryKind::File {
                size: DOC.len() as u64
            }
        )]
    );
    assert_eq!(
        paths(&f),
        [
            "".to_string(),
            format!("/git/commits/{COMMIT}"),
            format!("/git/trees/{ROOT}"),
            format!("/git/trees/{DOCS}"),
            "".to_string()
        ]
    );
    let all = f.seen.borrow().join(" ");
    assert!(!all.contains("recursive") && !all.contains("/contents") && !all.contains("blobs"));
}

#[test]
fn root_listing_is_sorted_and_marks_unreadable_entries() {
    let sha = "1111111111111111111111111111111111111111";
    let (a, _) = setup(vec![(
        format!("{REPO}/git/trees/{ROOT}"),
        vec![tree(
            ROOT,
            vec![
                entry("z.rs", "100644", "blob", sha, Some(3)),
                entry("link", "120000", "blob", sha, Some(1)),
                entry("sub", "160000", "commit", sha, None),
                entry("src", "040000", "tree", DOCS, None),
                entry("bad name", "100644", "blob", sha, Some(1)),
                entry("my crate", "040000", "tree", DOCS, None),
            ],
        )],
    )]);
    use EntryKind::*;
    assert_eq!(
        names(list(&a, COMMIT, "")),
        [
            ("bad name".to_string(), Unsupported),
            ("link".to_string(), Unsupported),
            ("my crate".to_string(), UnreadableDir),
            ("src".to_string(), Dir),
            ("sub".to_string(), Unsupported),
            ("z.rs".to_string(), File { size: 3 }),
        ]
    );
}

#[test]
fn absent_commit_directory_or_a_file_in_the_path_is_missing() {
    let sha = "1111111111111111111111111111111111111111";
    let (a, _) = setup(vec![
        (
            format!("{REPO}/git/trees/{ROOT}"),
            vec![tree(
                ROOT,
                vec![
                    entry("docs", "040000", "tree", DOCS, None),
                    entry("f.rs", "100644", "blob", sha, Some(1)),
                ],
            )],
        ),
        (
            format!("{REPO}/git/commits/{}", "f".repeat(40)),
            vec![(404, b"{}".to_vec())],
        ),
    ]);
    for (commit, dir) in [
        (COMMIT, "nope"),
        (COMMIT, "f.rs"),
        (COMMIT, "docs/x/y"),
        (&"f".repeat(40)[..], ""),
    ] {
        assert_eq!(list(&a, commit, dir), Ok(ListOutcome::Missing), "{dir}");
    }
}

#[test]
fn incomplete_or_ambiguous_listings_fail_closed() {
    let sha = "1111111111111111111111111111111111111111";
    let bad: Vec<Reply> = vec![
        ok(json!({"sha": ROOT, "truncated": true, "tree": []})),
        ok(json!({"sha": ROOT, "tree": []})),
        ok(json!({"sha": DOCS, "truncated": false, "tree": []})),
        tree(
            ROOT,
            vec![
                entry("a.rs", "100644", "blob", sha, Some(1)),
                entry("a.rs", "100644", "blob", sha, Some(2)),
            ],
        ),
        tree(ROOT, vec![entry("a.rs", "100644", "blob", sha, None)]),
    ];
    for reply in bad {
        let (a, _) = setup(vec![(format!("{REPO}/git/trees/{ROOT}"), vec![reply])]);
        assert_eq!(list(&a, COMMIT, ""), Err(SourceReadError::Unavailable));
    }
}

fn req<'a>(scope: &'a SourceScope, repo: &'a str, commit: &'a str) -> ListRequest<'a> {
    ListRequest {
        scope,
        repository_id: repo,
        commit,
        dir: "",
    }
}

#[test]
fn listing_is_denied_for_an_unconfigured_repository_scope_or_short_commit() {
    let (a, f) = setup(vec![]);
    let other = SourceScope {
        source: SourceKind::GitHub,
        id: "other".into(),
    };
    assert_eq!(
        a.list(&req(&other, "7", COMMIT)),
        Err(SourceReadError::Unauthorized)
    );
    assert_eq!(
        a.list(&req(&scope(), "8", COMMIT)),
        Err(SourceReadError::Unauthorized)
    );
    assert_eq!(
        a.list(&req(&scope(), "7", "main")),
        Err(SourceReadError::Unauthorized)
    );
    assert!(f.seen.borrow().is_empty());
}

#[test]
fn identity_change_during_a_listing_discards_it() {
    let (a, f) = setup(vec![]);
    *f.revoke_after.borrow_mut() = Some(format!("{REPO}/git/trees/{ROOT}"));
    assert_eq!(list(&a, COMMIT, ""), Err(SourceReadError::Unauthorized));
}

#[test]
fn producer_runs_end_to_end_over_the_adapter_with_no_other_endpoint() {
    // DOC is only text to the producer; its known blob ID stands in for a Rust file.
    let size = DOC.len() as u64;
    let (a, f) = setup(vec![(
        format!("{REPO}/git/trees/{ROOT}"),
        vec![tree(
            ROOT,
            vec![
                entry("docs", "040000", "tree", DOCS, None),
                entry("lib.rs", "100644", "blob", DOC_ID, Some(size)),
            ],
        )],
    )]);
    let out = portfolio_app::source_producer::produce(
        &a,
        &a,
        &scope(),
        "7",
        COMMIT,
        portfolio_app::source_producer::Limits::CEILING,
    )
    .unwrap();
    assert!(out.complete, "{:?}", out.bundle.skipped);
    assert_eq!(out.bundle.files.len(), 1);
    assert_eq!(out.bundle.files[0].text, DOC);
    let all = f.seen.borrow().join(" ");
    assert!(!all.contains("recursive") && !all.contains("/contents") && !all.contains("raw."));
}

fn read_any(a: &impl ContentReadPort, path: &str) -> Result<ContentOutcome, SourceReadError> {
    let scope = scope();
    a.read(&ContentRead {
        scope: &scope,
        repository_id: "7",
        commit: COMMIT,
        path,
        max_bytes: 4096,
    })
}

#[test]
fn a_request_budget_refuses_further_requests_and_flags_the_run() {
    let (_, fake) = setup(vec![]);
    let (used, exceeded) = (Cell::new(0), Cell::new(false));
    let zero = std::time::Duration::ZERO;
    let adapter = GitHubAdapter::new(
        GitHubPolicy {
            scope: scope(),
            organizations: BTreeSet::new(),
            public_users: BTreeSet::new(),
            allowed_owners: BTreeSet::from(["acme".into()]),
            repository_ids: BTreeSet::from([7]),
            repositories: BTreeMap::from([("acme/tool".into(), 7)]),
        },
        GitHubCredential::new(TOKEN.into()).unwrap(),
        Budgeted::new(fake.clone(), 3, &used, &exceeded),
        fake.access.clone(),
        Clock,
        RetryPolicy::new(1, zero, zero, zero).unwrap(),
        NoWait,
    )
    .unwrap();
    // A pinned read of docs/ARCH.md needs six requests; the fourth is refused.
    assert!(read_any(&adapter, "docs/ARCH.md").is_err());
    assert!(exceeded.get());
    assert_eq!(used.get(), 3);
    assert_eq!(
        fake.seen.borrow().len(),
        3,
        "nothing past the budget reached the transport"
    );

    // A budget that is large enough never trips.
    let (used, exceeded) = (Cell::new(0), Cell::new(false));
    let adapter = GitHubAdapter::new(
        GitHubPolicy {
            scope: scope(),
            organizations: BTreeSet::new(),
            public_users: BTreeSet::new(),
            allowed_owners: BTreeSet::from(["acme".into()]),
            repository_ids: BTreeSet::from([7]),
            repositories: BTreeMap::from([("acme/tool".into(), 7)]),
        },
        GitHubCredential::new(TOKEN.into()).unwrap(),
        Budgeted::new(setup(vec![]).1, 6, &used, &exceeded),
        Access(Rc::new(Cell::new(1))),
        Clock,
        RetryPolicy::new(1, zero, zero, zero).unwrap(),
        NoWait,
    )
    .unwrap();
    assert!(matches!(
        read_any(&adapter, "docs/ARCH.md"),
        Ok(ContentOutcome::Found { .. })
    ));
    assert!((used.get(), exceeded.get()) == (6, false));
}
