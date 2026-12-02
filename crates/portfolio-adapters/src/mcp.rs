//! Minimal MCP server over stdio (#1047). Newline-delimited JSON-RPC 2.0: transport and protocol
//! only, no portfolio types. Tools are read-only by construction: the host supplies the list and
//! the call function, and this adapter has no write path, no HTTP and no dependency beyond serde.
//!
//! Reads are bounded and synchronous, so a `notifications/cancelled` can never reach a call that is
//! still running; it is accepted and ignored, which the protocol allows. Requests are answered in
//! order and one bad line never ends the session.
use serde_json::{json, Value as Json};
use std::io::{BufRead, Write};

/// Protocol revision this adapter speaks. A client asking for another is told this one.
pub const PROTOCOL_VERSION: &str = "2024-11-05";

/// What the host exposes: tool definitions and the call function (`Err` is a tool-level error).
pub struct Host<'a> {
    pub name: &'a str,
    pub version: &'a str,
    pub tools: Vec<Json>,
    pub call: &'a dyn Fn(&str, &Json) -> Result<Json, String>,
}

fn ok(id: &Json, result: Json) -> Json {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}
fn err(id: &Json, code: i32, message: &str) -> Json {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// Handle one parsed message. `None` for notifications, which never get a response.
pub fn handle(host: &Host, msg: &Json) -> Option<Json> {
    let id = msg.get("id");
    let method = msg.get("method").and_then(Json::as_str);
    let (Some(id), Some(method)) = (id, method) else {
        // A notification, a stray response or a malformed object: no reply without a request id.
        return (id.is_some() && method.is_none())
            .then(|| err(id.unwrap_or(&Json::Null), -32600, "invalid request"));
    };
    let params = msg.get("params").cloned().unwrap_or(Json::Null);
    Some(match method {
        "initialize" => ok(
            id,
            json!({"protocolVersion": PROTOCOL_VERSION,
            "capabilities": {"tools": {"listChanged": false}},
            "serverInfo": {"name": host.name, "version": host.version}}),
        ),
        "ping" => ok(id, json!({})),
        "tools/list" => ok(id, json!({"tools": host.tools})),
        "tools/call" => {
            let Some(name) = params.get("name").and_then(Json::as_str) else {
                return Some(err(id, -32602, "missing tool name"));
            };
            if !host.tools.iter().any(|t| t["name"] == name) {
                return Some(err(id, -32602, &format!("unknown tool: {name}")));
            }
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match (host.call)(name, &args) {
                Ok(v) => ok(
                    id,
                    json!({"content": [{"type": "text", "text": v.to_string()}], "structuredContent": v, "isError": false}),
                ),
                Err(e) => ok(
                    id,
                    json!({"content": [{"type": "text", "text": e}], "isError": true}),
                ),
            }
        }
        _ => err(id, -32601, "method not found"),
    })
}

/// Serve until the input ends. Blank lines are skipped; a line that is not valid UTF-8 or not valid
/// JSON gets one parse error and the session continues.
pub fn serve(host: &Host, mut input: impl BufRead, mut output: impl Write) -> std::io::Result<()> {
    let mut frame = Vec::new();
    loop {
        frame.clear();
        if input.read_until(b'\n', &mut frame)? == 0 {
            return Ok(());
        }
        let reply = match std::str::from_utf8(&frame) {
            Ok(text) if text.trim().is_empty() => continue,
            Ok(text) => match serde_json::from_str::<Json>(text) {
                Ok(msg) => handle(host, &msg),
                Err(_) => Some(err(&Json::Null, -32700, "parse error")),
            },
            Err(_) => Some(err(&Json::Null, -32700, "parse error")),
        };
        if let Some(r) = reply {
            writeln!(output, "{r}")?;
            output.flush()?;
        }
    }
}
