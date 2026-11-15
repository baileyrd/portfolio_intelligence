//! The curl transport against a stand-in `curl` script: the real process
//! boundary (argv, stdin, stdout, exit status) without network or TLS.
#![cfg(unix)]
use portfolio_adapters::github::*;
use portfolio_app::sync::*;
use portfolio_domain::source::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
const TOKEN: &str = "synthetic-secret-token";
const ENDPOINT: &str = "/orgs/acme/repos";
const BODY: &str = r#"[{"id":1,"owner":{"login":"acme"},"name":"a","private":true,"archived":false,"fork":false}]"#;

struct Access;
impl GitHubAccess for Access {
    fn revision(&self, _: &SourceScope) -> Option<String> {
        Some("1".into())
    }
}
struct Fake(PathBuf);
impl Fake {
    fn new(canned: &[u8], exit: i32) -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "portfolio-curl-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("canned"), canned).unwrap();
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{d}/argv'\ncat > '{d}/stdin'\ncat '{d}/canned'\nexit {exit}\n",
            d = dir.display()
        );
        let program = dir.join("curl");
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self(dir)
    }
    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join(name)).unwrap()
    }
    fn fetch(&self, etag: Option<&str>) -> Result<Refresh, FetchError> {
        adapter(self.0.join("curl")).fetch(ENDPOINT, 1, etag)
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn adapter(
    program: impl AsRef<Path>,
) -> GitHubAdapter<CurlTransport, Access, SystemClock, SystemPacer> {
    let zero = std::time::Duration::ZERO;
    GitHubAdapter::new(
        GitHubPolicy {
            scope: SourceScope {
                source: SourceKind::GitHub,
                id: "synthetic-private-scope".into(),
            },
            organizations: BTreeSet::from(["acme".into()]),
            public_users: BTreeSet::new(),
            allowed_owners: BTreeSet::from(["acme".into()]),
            repository_ids: BTreeSet::from([1]),
            repositories: BTreeMap::new(),
        },
        GitHubCredential::new(TOKEN.into()).unwrap(),
        CurlTransport::with_program(program.as_ref().into()),
        Access,
        SystemClock,
        RetryPolicy::new(1, zero, zero, zero).unwrap(),
        SystemPacer,
    )
    .unwrap()
}
fn http(status: &str, headers: &[&str], body: &str) -> Vec<u8> {
    let mut s = format!("HTTP/1.1 {status}\r\n");
    for h in headers {
        s += &format!("{h}\r\n");
    }
    s += &format!("\r\n{body}");
    s.into_bytes()
}

#[test]
fn token_travels_on_stdin_only_and_flags_forbid_redirects() {
    let fake = Fake::new(&http("200 OK", &["ETag: \"v1\""], BODY), 0);
    let Ok(Refresh::Modified(page)) = fake.fetch(None) else {
        panic!("expected a modified page")
    };
    assert_eq!(page.etag.as_deref(), Some("\"v1\""));
    assert_eq!(page.records.len(), 1);
    let argv = fake.read("argv");
    assert!(!argv.contains(TOKEN), "token leaked into argv");
    assert_eq!(argv.lines().next(), Some("-q"));
    for flag in [
        "--proto\n=https",
        "--max-redirs\n0",
        "--include",
        "--max-time",
    ] {
        assert!(argv.contains(flag), "missing {flag}");
    }
    assert!(!argv.lines().any(|l| l == "-L" || l == "--location"));
    assert!(!argv.contains("If-None-Match"));
    let stdin = fake.read("stdin");
    assert!(stdin.contains(&format!("Authorization: Bearer {TOKEN}")));
    assert!(stdin.contains("url = \"https://api.github.com/orgs/acme/repos?per_page=100&page=1\""));
}
#[test]
fn conditional_request_sends_validator_and_maps_304() {
    let fake = Fake::new(&http("304 Not Modified", &["ETag: \"v2\""], ""), 0);
    let result = fake.fetch(Some("\"v1\""));
    assert!(matches!(
        result,
        Ok(Refresh::NotModified { etag: Some(ref e), .. }) if e == "\"v2\""
    ));
    assert!(fake.read("argv").contains("If-None-Match: \"v1\""));
}
#[test]
fn redirect_is_inaccessible_not_followed() {
    let fake = Fake::new(
        &http("302 Found", &["Location: https://evil.example/"], ""),
        0,
    );
    assert!(matches!(
        fake.fetch(None),
        Err(FetchError::Interrupted(Interruption::Inaccessible))
    ));
}
#[test]
fn unauthorized_aborts() {
    let fake = Fake::new(&http("401 Unauthorized", &[], "{}"), 0);
    assert!(matches!(
        fake.fetch(None),
        Err(FetchError::Fatal(SourceReadError::Unauthorized))
    ));
}
#[test]
fn timeout_connect_and_other_exit_codes_are_unavailable() {
    for code in [28, 7, 1] {
        let fake = Fake::new(b"", code);
        assert!(matches!(
            fake.fetch(None),
            Err(FetchError::Interrupted(Interruption::Unavailable))
        ));
    }
}
#[test]
fn oversized_body_is_refused() {
    let fake = Fake::new(&http("200 OK", &[], &"x".repeat(1_048_577)), 0);
    assert!(matches!(
        fake.fetch(None),
        Err(FetchError::Interrupted(Interruption::Unavailable))
    ));
}
#[test]
fn missing_program_is_unavailable() {
    assert!(matches!(
        adapter("/nonexistent/curl").fetch(ENDPOINT, 1, None),
        Err(FetchError::Interrupted(Interruption::Unavailable))
    ));
}

#[test]
fn parser_maps_headers_and_merges_links() {
    let raw = http(
        "403 Forbidden",
        &[
            "Retry-After: 30",
            "X-RateLimit-Remaining: 0",
            "x-ratelimit-reset: 1700000000",
            "Link: <a>; rel=\"next\"",
            "link: <b>; rel=\"last\"",
        ],
        "body",
    );
    let r = parse_response(&raw, 100).unwrap();
    assert_eq!(r.status, 403);
    assert_eq!(r.body, b"body");
    assert_eq!(r.rate.retry_after.as_deref(), Some("30"));
    assert_eq!(r.rate.remaining.as_deref(), Some("0"));
    assert_eq!(r.rate.reset.as_deref(), Some("1700000000"));
    assert_eq!(
        r.link.as_deref(),
        Some("<a>; rel=\"next\", <b>; rel=\"last\"")
    );
}
#[test]
fn parser_fails_closed_on_ambiguity() {
    let dup = http("200 OK", &["ETag: \"a\"", "etag: \"b\""], "");
    let cases: [&[u8]; 6] = [
        &dup,
        b"HTTP/1.1 200 OK\r\nETag: \"a\"",
        b"HTTP/2 200\r\n\r\n",
        b"garbage\r\n\r\n",
        b"HTTP/1.1 999 X\r\n\r\n",
        b"HTTP/1.1 200 OK\r\nno-colon\r\n\r\n",
    ];
    for raw in cases {
        assert!(parse_response(raw, 100).is_err(), "{raw:?}");
    }
    assert!(parse_response(&http("200 OK", &[], "0123456789"), 9).is_err());
    assert!(parse_response(&http("200 OK", &[], "012345678"), 9).is_ok());
}
#[test]
fn rfc3339_matches_known_instants() {
    assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
    assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
    assert_eq!(rfc3339(1_794_329_603), "2026-11-10T16:53:23Z");
}
