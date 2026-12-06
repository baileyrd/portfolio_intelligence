//! Loopback-only, read-only server for the workbench page (U9, D127, D131).
//!
//! It answers `GET /` with the same self-contained page the snapshot command writes, rebuilt on every
//! request: the policy, registry and sources are read again each time, so a revoked grant takes effect
//! at once and a hidden source leaves no trace (D43). It binds to 127.0.0.1 only, accepts only GET,
//! rejects a Host or Origin that is not this server, and sends no CORS headers (DNS-rebinding and
//! cross-origin defence). There is no write path, no action and no outbound connection. It is hand-written
//! on `std::net` because no HTTP dependency is approved (D14).
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::time::Duration;

/// A request head larger than this is refused; there is no body to read on a GET.
const MAX_HEAD: usize = 8 * 1024;
const IO_TIMEOUT: Duration = Duration::from_secs(5);
const END_OF_HEAD: &[u8] = b"\r\n\r\n";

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
pub fn respond(head: &str, port: u16, build: &dyn Fn() -> Result<String, String>) -> Vec<u8> {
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
    let allowed = [
        format!("127.0.0.1:{port}"),
        format!("localhost:{port}"),
        format!("[::1]:{port}"),
    ];
    // A missing, repeated or foreign Host is refused: a rebound DNS name must not reach the page.
    match header("host") {
        (Some(h), false) if allowed.iter().any(|a| a.eq_ignore_ascii_case(h)) => {}
        _ => return response("403 Forbidden", &[], "Forbidden."),
    }
    if let (Some(o), _) = header("origin") {
        if !allowed
            .iter()
            .any(|a| format!("http://{a}").eq_ignore_ascii_case(o))
        {
            return response("403 Forbidden", &[], "Forbidden.");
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

fn read_head(stream: &mut TcpStream) -> Option<String> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        if let Some(end) = buf.windows(4).position(|w| w == END_OF_HEAD) {
            return String::from_utf8(buf[..end].to_vec()).ok();
        }
        if buf.len() > MAX_HEAD {
            return None;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
}

/// Serve one connection at a time until the process ends. A slow client is cut off after the timeout.
pub fn run(listener: &TcpListener, build: &dyn Fn() -> Result<String, String>) {
    let Ok(local) = listener.local_addr() else {
        return;
    };
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
        let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
        let out = match read_head(&mut stream) {
            Some(head) => respond(&head, local.port(), build),
            None => response("400 Bad Request", &[], "Bad request."),
        };
        let _ = stream.write_all(&out);
        let _ = stream.flush();
    }
}
