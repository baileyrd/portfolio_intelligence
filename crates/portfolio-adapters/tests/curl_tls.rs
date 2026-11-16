//! The curl transport against the real `curl` binary and a loopback TLS server
//! (Python stdlib, self-signed certificate for api.github.com). Only the
//! connect target and CA are redirected, by a wrapper script; the transport's
//! own flags, framing, bounds and redirect/TLS behaviour are the real ones.
//! Needs `curl`, `openssl` and `python3` on PATH.
#![cfg(unix)]
use portfolio_adapters::github::*;
use portfolio_app::sync::*;
use portfolio_domain::source::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{BufRead, BufReader},
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
const TOKEN: &str = "synthetic-secret-token";
const ENDPOINT: &str = "/orgs/acme/repos";
const BODY: &str = r#"[{"id":1,"owner":{"login":"acme"},"name":"a","private":true,"archived":false,"fork":false}]"#;
/// Scenario by `page`: 1 = 200+ETag, 2 = 304 iff the validator matches,
/// 3 = redirect, 4 = body over the 1 MiB bound, 5 = 401, 6 = stalls past
/// the client's patience (never answered).
const SERVER: &str = r#"
import http.server, ssl, sys, time, urllib.parse
log = open(sys.argv[3], "a", buffering=1)
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        u = urllib.parse.urlparse(self.path)
        page = urllib.parse.parse_qs(u.query).get("page", ["0"])[0]
        log.write("%s page=%s auth=%s inm=%s\n" % (u.path, page, self.headers.get("Authorization"), self.headers.get("If-None-Match")))
        if u.path != "/orgs/acme/repos": return self.send_error(404)
        if page == "1":
            body = sys.argv[4].encode()
            self.send_response(200); self.send_header("ETag", '"v1"')
        elif page == "2" and self.headers.get("If-None-Match") == '"v1"':
            self.send_response(304); self.send_header("ETag", '"v1"'); self.send_header("Content-Length", "0"); self.end_headers(); return
        elif page == "3":
            self.send_response(302); self.send_header("Location", "/elsewhere"); self.send_header("Content-Length", "0"); self.end_headers(); return
        elif page == "4":
            body = b"x" * 1300000; self.send_response(200)
        elif page == "5":
            body = b"{}"; self.send_response(401)
        elif page == "6":
            time.sleep(60); return
        else:
            return self.send_error(500)
        self.send_header("Content-Length", str(len(body))); self.end_headers()
        try: self.wfile.write(body)
        except OSError: pass
ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
ctx.load_cert_chain(sys.argv[1], sys.argv[2])
s = http.server.HTTPServer(("127.0.0.1", 0), H)
s.socket = ctx.wrap_socket(s.socket, server_side=True)
print(s.server_address[1], flush=True)
s.serve_forever()
"#;

struct Access;
impl GitHubAccess for Access {
    fn revision(&self, _: &SourceScope) -> Option<String> {
        Some("1".into())
    }
}
struct Fixture {
    dir: PathBuf,
    server: Child,
}
impl Fixture {
    fn new() -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "portfolio-tls-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let (cert, key) = (dir.join("cert.pem"), dir.join("key.pem"));
        let made = Command::new("openssl")
            .args([
                "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
            ])
            .args(["-subj", "/CN=api.github.com"])
            .args(["-addext", "subjectAltName=DNS:api.github.com"])
            .arg("-keyout")
            .arg(&key)
            .arg("-out")
            .arg(&cert)
            .output()
            .expect("openssl is required for this test");
        assert!(made.status.success(), "openssl failed");
        std::fs::write(dir.join("server.py"), SERVER).unwrap();
        let mut server = Command::new("python3")
            .arg("-I")
            .arg(dir.join("server.py"))
            .args([&cert, &key, &dir.join("requests")])
            .arg(BODY)
            .stdout(Stdio::piped())
            .spawn()
            .expect("python3 is required for this test");
        let mut port = String::new();
        BufReader::new(server.stdout.take().unwrap())
            .read_line(&mut port)
            .unwrap();
        let port: u16 = port.trim().parse().expect("server did not report a port");
        // Wrappers: trusting the fixture CA, no extra trust, and trusting with a
        // 2 s total bound (a later `--max-time` wins) so the real stall test is quick.
        for (name, ca, extra) in [
            ("curl", true, ""),
            ("curl-untrusted", false, ""),
            ("curl-short", true, " --max-time 2"),
        ] {
            let trust = if ca {
                format!(" --cacert '{}'", cert.display())
            } else {
                String::new()
            };
            let script =
                format!("#!/bin/sh\nexec curl \"$@\" --noproxy '*' --connect-to api.github.com:443:127.0.0.1:{port}{trust}{extra}\n");
            let path = dir.join(name);
            std::fs::write(&path, script).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        Self { dir, server }
    }
    fn fetch(&self, program: &str, page: u32, etag: Option<&str>) -> Result<Refresh, FetchError> {
        let zero = Duration::ZERO;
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
            CurlTransport::with_program(self.dir.join(program)),
            Access,
            SystemClock,
            RetryPolicy::new(1, zero, zero, zero).unwrap(),
            SystemPacer,
        )
        .unwrap()
        .fetch(ENDPOINT, page, etag)
    }
    fn requests(&self) -> String {
        std::fs::read_to_string(self.dir.join("requests")).unwrap_or_default()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn real_tls_response_is_framed_authenticated_and_conditional() {
    let f = Fixture::new();
    let Ok(Refresh::Modified(page)) = f.fetch("curl", 1, None) else {
        panic!("expected a modified page")
    };
    assert_eq!(
        (page.etag.as_deref(), page.records.len()),
        (Some("\"v1\""), 1)
    );
    assert!(matches!(
        f.fetch("curl", 2, Some("\"v1\"")),
        Ok(Refresh::NotModified { .. })
    ));
    let log = f.requests();
    assert!(log.contains(&format!("page=1 auth=Bearer {TOKEN} inm=None")));
    assert!(log.contains("page=2") && log.contains("inm=\"v1\""));
}
#[test]
fn real_redirect_is_not_followed() {
    let f = Fixture::new();
    assert!(matches!(
        f.fetch("curl", 3, None),
        Err(FetchError::Interrupted(Interruption::Inaccessible))
    ));
    assert!(
        !f.requests().contains("/elsewhere"),
        "redirect was followed"
    );
}
#[test]
fn real_oversized_body_is_refused() {
    let f = Fixture::new();
    assert!(matches!(
        f.fetch("curl", 4, None),
        Err(FetchError::Interrupted(Interruption::Unavailable))
    ));
}
#[test]
fn real_credential_rejection_aborts() {
    let f = Fixture::new();
    assert!(matches!(
        f.fetch("curl", 5, None),
        Err(FetchError::Fatal(SourceReadError::Unauthorized))
    ));
}
#[test]
fn untrusted_certificate_never_reaches_the_server() {
    let f = Fixture::new();
    assert!(matches!(
        f.fetch("curl-untrusted", 1, None),
        Err(FetchError::Interrupted(Interruption::Unavailable))
    ));
    assert!(
        f.requests().is_empty(),
        "token was sent over unverified TLS"
    );
}
#[test]
fn real_stalled_server_times_out_as_unavailable() {
    let f = Fixture::new();
    let started = std::time::Instant::now();
    assert!(matches!(
        f.fetch("curl-short", 6, None),
        Err(FetchError::Interrupted(Interruption::Unavailable))
    ));
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "stall was not cut off by the request bound"
    );
    assert!(
        f.requests().contains("page=6"),
        "request never reached the server"
    );
}
