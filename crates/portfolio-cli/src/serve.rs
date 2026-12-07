//! Loopback-only, read-only server for the workbench page (U9, D127, D131).
//!
//! It answers `GET /` with the same self-contained page the snapshot command writes, rebuilt on every
//! request: the policy, registry and sources are read again each time, so a revoked grant takes effect
//! at once and a hidden source leaves no trace (D43). It binds to 127.0.0.1 only, accepts only GET,
//! rejects a Host or Origin that is not this server, and sends no CORS headers (DNS-rebinding and
//! cross-origin defence). Every request must also carry this launch's access token (see [`Token`]). There is no write path, no action and no outbound connection. It is hand-written
//! on `std::net` because no HTTP dependency is approved (D14).
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

/// A request head larger than this is refused; there is no body to read on a GET.
const MAX_HEAD: usize = 8 * 1024;
/// The whole request head must arrive within this time, not each read: a client that trickles bytes
/// cannot hold the one-connection-at-a-time server past it.
const HEAD_DEADLINE: Duration = Duration::from_secs(5);
/// The whole response must be written within this time, not each write: a client that drains a large
/// page slowly cannot hold the one-connection-at-a-time server past it.
const WRITE_DEADLINE: Duration = Duration::from_secs(5);
const END_OF_HEAD: &[u8] = b"\r\n\r\n";

/// A fresh random access token for one launch of the server. It lives in memory only and has no `Debug`
/// or `Display`, so it cannot reach a log by accident; the caller shows it once to the operator.
pub struct Token(String);

impl Token {
    /// 32 bytes from the operating system's random source, hex encoded. Fails closed: with no such source
    /// there is no token and so no server.
    pub fn generate() -> std::io::Result<Token> {
        let mut raw = [0u8; 32];
        std::fs::File::open("/dev/urandom")?.read_exact(&mut raw)?;
        Ok(Token(raw.iter().map(|b| format!("{b:02x}")).collect()))
    }

    /// The text to show the operator once.
    pub fn reveal(&self) -> &str {
        &self.0
    }

    /// Whether an `Authorization` value is HTTP Basic with this token as the password. The user name is
    /// ignored, because a browser prompts for both and the operator should not have to pick one.
    fn accepts(&self, authorization: &str) -> bool {
        let Some((scheme, credentials)) = authorization.split_once(' ') else {
            return false;
        };
        if !scheme.eq_ignore_ascii_case("basic") {
            return false;
        }
        let Some(decoded) = b64_decode(credentials.trim()) else {
            return false;
        };
        let Some(colon) = decoded.iter().position(|&b| b == b':') else {
            return false;
        };
        same(&decoded[colon + 1..], self.0.as_bytes())
    }
}

/// Equality that does not stop at the first differing byte.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// Standard-alphabet base64 with padding, the only form a browser sends.
fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let s = s.as_bytes();
    if !s.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    for (i, quad) in s.chunks(4).enumerate() {
        let pad = quad.iter().rev().take_while(|&&c| c == b'=').count();
        if pad > 2 || (pad > 0 && (i + 1) * 4 != s.len()) {
            return None;
        }
        let mut n = 0u32;
        for &c in &quad[..4 - pad] {
            let v = match c {
                b'A'..=b'Z' => c - b'A',
                b'a'..=b'z' => c - b'a' + 26,
                b'0'..=b'9' => c - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return None,
            };
            n = n << 6 | u32::from(v);
        }
        n <<= 6 * pad;
        out.extend_from_slice(&n.to_be_bytes()[1..4 - pad]);
    }
    Some(out)
}

/// Bind to the loopback interface only. Port 0 asks the system for a free port.
pub fn bind(port: u16) -> std::io::Result<TcpListener> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port))
}

fn response(status: &str, extra: &[(&str, &str)], body: &str) -> Vec<u8> {
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCross-Origin-Resource-Policy: same-origin\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in extra {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    let mut out = head.into_bytes();
    out.extend_from_slice(body.as_bytes());
    out
}

/// The answer to one request head. `build` makes the page; its error is logged by the caller and never
/// shown, so a path or a database message is not sent to the browser.
pub fn respond(
    head: &str,
    port: u16,
    token: &Token,
    build: &dyn Fn() -> Result<String, String>,
) -> Vec<u8> {
    let mut lines = head.split("\r\n");
    let mut request = lines.next().unwrap_or("").split(' ');
    let (method, target, version) = (
        request.next().unwrap_or(""),
        request.next().unwrap_or(""),
        request.next().unwrap_or(""),
    );
    if !version.starts_with("HTTP/1.") || request.next().is_some() {
        return response("400 Bad Request", &[], "Bad request.");
    }
    let rest: Vec<&str> = lines.collect();
    // The value of a header and whether it was repeated.
    let header = |name: &str| {
        let mut found = rest.iter().filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim().eq_ignore_ascii_case(name).then(|| v.trim())
        });
        let first = found.next();
        (first, found.next().is_some())
    };
    let mut allowed = vec![
        format!("127.0.0.1:{port}"),
        format!("localhost:{port}"),
        format!("[::1]:{port}"),
    ];
    // Browsers drop the default port from the authority they send, so on port 80 the bare loopback
    // names are this server too. On every other port an omitted port names a different server.
    if port == 80 {
        allowed.extend(["127.0.0.1", "localhost", "[::1]"].map(String::from));
    }
    // A missing, repeated or foreign Host is refused: a rebound DNS name must not reach the page.
    match header("host") {
        (Some(h), false) if allowed.iter().any(|a| a.eq_ignore_ascii_case(h)) => {}
        _ => return response("403 Forbidden", &[], "Forbidden."),
    }
    // A repeated Origin is refused like a repeated Host: which one a browser meant is not for us to guess.
    match header("origin") {
        (None, _) => {}
        (Some(o), false)
            if allowed
                .iter()
                .any(|a| format!("http://{a}").eq_ignore_ascii_case(o)) => {}
        _ => return response("403 Forbidden", &[], "Forbidden."),
    }
    // Nothing below this line is reached without the token: not a method, a path, or a page build. A
    // missing, repeated or wrong credential is the same answer, and it names the Basic scheme so a
    // browser prompts once and then resends the credential itself (it never goes in the URL).
    match header("authorization") {
        (Some(a), false) if token.accepts(a) => {}
        _ => {
            return response(
                "401 Unauthorized",
                &[(
                    "WWW-Authenticate",
                    "Basic realm=\"workbench\", charset=\"UTF-8\"",
                )],
                "Unauthorized.",
            )
        }
    }
    if method != "GET" {
        return response("405 Method Not Allowed", &[("Allow", "GET")], "Read only.");
    }
    if target != "/" && target != "/index.html" {
        return response("404 Not Found", &[], "Not found.");
    }
    match build() {
        Ok(page) => response("200 OK", &[], &page),
        Err(e) => {
            eprintln!("error: {e}");
            response(
                "500 Internal Server Error",
                &[],
                "The page could not be built. The reason is on the server's console.",
            )
        }
    }
}

fn read_head(stream: &mut TcpStream, limit: Duration) -> Option<String> {
    let deadline = Instant::now() + limit;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        if let Some(end) = buf.windows(4).position(|w| w == END_OF_HEAD) {
            return String::from_utf8(buf[..end].to_vec()).ok();
        }
        if buf.len() > MAX_HEAD {
            return None;
        }
        // Each read may wait only for what is left of the overall deadline.
        let left = deadline.checked_duration_since(Instant::now())?;
        if left.is_zero() || stream.set_read_timeout(Some(left)).is_err() {
            return None;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
}

/// Write all of `out` within `limit` overall. Each write may wait only for what is left of the deadline.
fn write_within(stream: &mut TcpStream, mut out: &[u8], limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    while !out.is_empty() {
        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
            return false;
        };
        if left.is_zero() || stream.set_write_timeout(Some(left)).is_err() {
            return false;
        }
        match stream.write(out) {
            Ok(0) | Err(_) => return false,
            Ok(n) => out = &out[n..],
        }
    }
    stream.flush().is_ok()
}

/// Serve one connection at a time until the process ends. A slow client is cut off after the timeout.
pub fn run(listener: &TcpListener, token: &Token, build: &dyn Fn() -> Result<String, String>) {
    let Ok(local) = listener.local_addr() else {
        return;
    };
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let out = match read_head(&mut stream, HEAD_DEADLINE) {
            Some(head) => respond(&head, local.port(), token, build),
            None => response("400 Bad Request", &[], "Bad request."),
        };
        let _ = write_within(&mut stream, &out, WRITE_DEADLINE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    fn pair() -> (TcpStream, TcpStream) {
        let l = bind(0).unwrap();
        let client = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        (client, l.accept().unwrap().0)
    }

    #[test]
    fn a_client_that_trickles_bytes_is_cut_off_at_the_overall_deadline() {
        let (mut client, mut server) = pair();
        let writer = thread::spawn(move || {
            // One byte every 60 ms never completes the head and never lets a single read time out.
            for b in b"GET / HTTP/1.1\r\nHost: x".iter().cycle().take(100) {
                if client.write_all(&[*b]).is_err() {
                    return;
                }
                thread::sleep(Duration::from_millis(60));
            }
        });
        let started = Instant::now();
        assert_eq!(read_head(&mut server, Duration::from_millis(300)), None);
        let took = started.elapsed();
        assert!(took < Duration::from_millis(900), "took {took:?}");
        drop(server);
        let _ = writer.join();
    }

    #[test]
    fn a_complete_head_inside_the_deadline_is_read() {
        let (mut client, mut server) = pair();
        client
            .write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n")
            .unwrap();
        assert_eq!(
            read_head(&mut server, Duration::from_secs(2)).as_deref(),
            Some("GET / HTTP/1.1\r\nHost: x")
        );
    }

    #[test]
    fn an_oversized_head_is_refused() {
        let (mut client, mut server) = pair();
        let big = vec![b'a'; MAX_HEAD + 2048];
        thread::spawn(move || {
            let _ = client.write_all(&big);
        });
        assert_eq!(read_head(&mut server, Duration::from_secs(2)), None);
    }

    #[test]
    fn a_slow_reader_is_cut_off_at_the_overall_write_deadline() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        let (mut client, mut server) = pair();
        // Larger than any socket buffer, so the write blocks until the reader drains it.
        let big = vec![b'x'; 64 * 1024 * 1024];
        let done = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&done);
        client
            .set_read_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        // Each write makes progress, but the whole would take far longer than the deadline.
        let drain = std::thread::spawn(move || {
            let mut chunk = [0u8; 4096];
            while !flag.load(Ordering::Relaxed) {
                let _ = client.read(&mut chunk);
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let started = Instant::now();
        assert!(!write_within(&mut server, &big, Duration::from_millis(300)));
        assert!(started.elapsed() < Duration::from_secs(3));
        done.store(true, Ordering::Relaxed);
        drain.join().unwrap();
    }

    fn page() -> Result<String, String> {
        Ok("PAGE".into())
    }
    fn token() -> Token {
        Token("t0k".into())
    }
    /// The credential a browser sends after the prompt: any user name, this token as the password.
    const AUTH: &str = "Authorization: Basic OnQwaw==";
    fn first_line(out: &[u8]) -> String {
        String::from_utf8_lossy(out)
            .lines()
            .next()
            .unwrap_or("")
            .to_string()
    }
    /// The status of a request that carries the right token.
    fn status(head: &str, port: u16) -> String {
        first_line(&respond(
            &format!("{head}\r\n{AUTH}"),
            port,
            &token(),
            &page,
        ))
    }
    /// The status of a request exactly as written, with no credential added.
    fn raw_status(head: &str) -> String {
        first_line(&respond(head, 80, &token(), &page))
    }
    const OK: &str = "HTTP/1.1 200 OK";
    const FORBIDDEN: &str = "HTTP/1.1 403 Forbidden";
    const UNAUTHORIZED: &str = "HTTP/1.1 401 Unauthorized";

    #[test]
    fn port_80_accepts_the_browser_normalized_bare_loopback_authority() {
        for host in ["127.0.0.1", "localhost", "[::1]", "LOCALHOST"] {
            let head = format!("GET / HTTP/1.1\r\nHost: {host}");
            assert_eq!(status(&head, 80), OK, "{host}");
            let with_origin = format!("{head}\r\nOrigin: http://{host}");
            assert_eq!(status(&with_origin, 80), OK, "origin {host}");
        }
        // The explicit form still works too.
        assert_eq!(status("GET / HTTP/1.1\r\nHost: 127.0.0.1:80", 80), OK);
        assert_eq!(
            status(
                "GET / HTTP/1.1\r\nHost: localhost\r\nOrigin: http://localhost:80",
                80
            ),
            OK
        );
    }

    #[test]
    fn port_80_still_refuses_wrong_hosts_foreign_origins_and_repeats() {
        for head in [
            "GET / HTTP/1.1\r\nHost: evil.example",
            "GET / HTTP/1.1\r\nHost: 127.0.0.1.evil.example",
            "GET / HTTP/1.1\r\nHost: 127.0.0.1:8080",
            "GET / HTTP/1.1\r\nHost: 0.0.0.0",
            "GET / HTTP/1.1\r\nHost: 192.168.1.5",
            "GET / HTTP/1.1\r\nHost: localhost\r\nOrigin: http://evil.example",
            "GET / HTTP/1.1\r\nHost: localhost\r\nOrigin: https://localhost",
            "GET / HTTP/1.1\r\nHost: localhost\r\nOrigin: null",
            "GET / HTTP/1.1\r\nHost: localhost\r\nHost: 127.0.0.1",
            "GET / HTTP/1.1\r\nHost: localhost\r\nOrigin: http://localhost\r\nOrigin: http://localhost",
            "GET / HTTP/1.1\r\nHost: localhost\r\nOrigin: http://localhost\r\nOrigin: http://evil.example",
            "GET / HTTP/1.1",
        ] {
            assert_eq!(status(head, 80), FORBIDDEN, "{head}");
        }
    }

    #[test]
    fn other_ports_still_require_the_explicit_port() {
        for port in [8080u16, 443, 81, 0] {
            for host in ["127.0.0.1", "localhost", "[::1]"] {
                let bare = format!("GET / HTTP/1.1\r\nHost: {host}");
                assert_eq!(status(&bare, port), FORBIDDEN, "bare {host} on {port}");
                let origin =
                    format!("GET / HTTP/1.1\r\nHost: {host}:{port}\r\nOrigin: http://{host}");
                assert_eq!(
                    status(&origin, port),
                    FORBIDDEN,
                    "bare origin {host} on {port}"
                );
                let ok = format!(
                    "GET / HTTP/1.1\r\nHost: {host}:{port}\r\nOrigin: http://{host}:{port}"
                );
                assert_eq!(status(&ok, port), OK, "explicit {host}:{port}");
            }
        }
    }

    #[test]
    fn only_the_launch_token_gets_past_the_door() {
        let base = "GET / HTTP/1.1\r\nHost: localhost";
        let basic = |user_pass: &str| format!("{base}\r\nAuthorization: Basic {}", b64(user_pass));
        // Right token: any user name, scheme case ignored.
        assert_eq!(raw_status(&basic(":t0k")), OK);
        assert_eq!(raw_status(&basic("operator:t0k")), OK);
        assert_eq!(
            raw_status(&format!("{base}\r\nauthorization: BASIC {}", b64(":t0k"))),
            OK
        );
        // Missing, wrong, truncated, extended, empty, no colon, other scheme, bad base64: all refused.
        for head in [
            base.to_string(),
            basic(":wrong"),
            basic(":t0"),
            basic(":t0kk"),
            basic(":"),
            basic("t0k"),
            basic("t0k:"),
            format!("{base}\r\nAuthorization: Bearer t0k"),
            format!("{base}\r\nAuthorization: Basic !!!!"),
            format!("{base}\r\nAuthorization: Basic"),
            format!("{base}\r\nAuthorization:"),
        ] {
            assert_eq!(raw_status(&head), UNAUTHORIZED, "{head}");
        }
        // A repeated credential is refused even when both are right, or when the first one is.
        let good = format!("Authorization: Basic {}", b64(":t0k"));
        let bad = format!("Authorization: Basic {}", b64(":nope"));
        for pair in [(&good, &good), (&good, &bad), (&bad, &good)] {
            let head = format!("{base}\r\n{}\r\n{}", pair.0, pair.1);
            assert_eq!(raw_status(&head), UNAUTHORIZED, "{head}");
        }
        // The token is never accepted in the URL.
        assert_eq!(
            raw_status("GET /?token=t0k HTTP/1.1\r\nHost: localhost"),
            UNAUTHORIZED
        );
    }

    #[test]
    fn an_unauthorized_request_never_builds_the_page_or_learns_what_exists() {
        let built = std::cell::Cell::new(0);
        let build = || {
            built.set(built.get() + 1);
            Ok("PAGE".to_string())
        };
        for head in [
            "GET / HTTP/1.1\r\nHost: localhost",
            "GET /index.html HTTP/1.1\r\nHost: localhost",
            "GET /nope HTTP/1.1\r\nHost: localhost",
            "POST / HTTP/1.1\r\nHost: localhost",
        ] {
            let out = respond(head, 80, &token(), &build);
            let text = String::from_utf8_lossy(&out);
            assert!(text.starts_with(UNAUTHORIZED), "{head}");
            assert!(
                text.contains("WWW-Authenticate: Basic"),
                "prompts a browser"
            );
            assert!(!text.contains("PAGE"));
        }
        assert_eq!(built.get(), 0, "no page was built");
        // The Host and Origin checks still come first.
        assert_eq!(
            raw_status("GET / HTTP/1.1\r\nHost: evil.example"),
            FORBIDDEN
        );
        // With the token the same request builds the page exactly once.
        let ok = respond(
            &format!("GET / HTTP/1.1\r\nHost: localhost\r\n{AUTH}"),
            80,
            &token(),
            &build,
        );
        assert!(String::from_utf8_lossy(&ok).starts_with(OK));
        assert_eq!(built.get(), 1);
    }

    #[test]
    fn a_new_launch_refuses_the_previous_launch_token() {
        let (first, second) = (Token::generate().unwrap(), Token::generate().unwrap());
        assert_eq!(first.reveal().len(), 64);
        assert!(first.reveal().bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(first.reveal(), second.reveal());
        let head = |t: &Token| {
            format!(
                "GET / HTTP/1.1\r\nHost: localhost\r\nAuthorization: Basic {}",
                b64(&format!("u:{}", t.reveal()))
            )
        };
        assert_eq!(first_line(&respond(&head(&first), 80, &first, &page)), OK);
        assert_eq!(
            first_line(&respond(&head(&first), 80, &second, &page)),
            UNAUTHORIZED
        );
        assert_eq!(first_line(&respond(&head(&second), 80, &second, &page)), OK);
    }

    #[test]
    fn base64_decodes_the_padded_standard_alphabet_and_nothing_else() {
        for (text, plain) in [
            ("", ""),
            ("Zg==", "f"),
            ("Zm8=", "fo"),
            ("Zm9v", "foo"),
            ("Zm9vYg==", "foob"),
        ] {
            assert_eq!(
                b64_decode(text).as_deref(),
                Some(plain.as_bytes()),
                "{text}"
            );
        }
        for bad in [
            "Zg", "Zg=", "Z===", "Zg==Zg==", "Zm9v!A==", "Zm 9", "Zm9=Zm9v",
        ] {
            assert_eq!(b64_decode(bad), None, "{bad}");
        }
    }

    /// Encode, for building test credentials.
    fn b64(plain: &str) -> String {
        const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        plain
            .as_bytes()
            .chunks(3)
            .flat_map(|c| {
                let n = c.iter().fold(0u32, |n, &b| n << 8 | u32::from(b)) << (8 * (3 - c.len()));
                (0..4).map(move |i| {
                    if i <= c.len() {
                        char::from(A[(n >> (18 - 6 * i) & 63) as usize])
                    } else {
                        '='
                    }
                })
            })
            .collect()
    }
}
