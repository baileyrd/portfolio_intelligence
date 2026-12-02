use portfolio_adapters::mcp::{handle, serve, Host, PROTOCOL_VERSION};
use serde_json::{json, Value};

fn host_call(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "echo" => Ok(json!({"echo": args})),
        _ => Err("boom".into()),
    }
}
fn host() -> Host<'static> {
    Host {
        name: "t",
        version: "0",
        tools: vec![
            json!({"name":"echo","description":"d","inputSchema":{"type":"object"}}),
            json!({"name":"fail","description":"d","inputSchema":{"type":"object"}}),
        ],
        call: &host_call,
    }
}
fn run(input: &str) -> Vec<Value> {
    let mut out = Vec::new();
    serve(&host(), input.as_bytes(), &mut out).unwrap();
    String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn discovery_negotiates_the_one_supported_version_and_lists_tools() {
    let r = run(concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"1999-01-01"}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#,
        "\n",
    ));
    assert_eq!(r.len(), 3, "a notification gets no reply");
    assert_eq!(r[0]["result"]["protocolVersion"], PROTOCOL_VERSION);
    assert!(r[0]["result"]["capabilities"].get("tools").is_some());
    assert_eq!(r[1]["result"]["tools"].as_array().unwrap().len(), 2);
    assert_eq!(r[2]["result"], json!({}));
}

#[test]
fn calls_return_structured_content_and_tool_errors_stay_in_band() {
    let r = run(concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"echo","arguments":{"a":1}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"fail","arguments":{}}}"#,
        "\n",
    ));
    assert_eq!(r[0]["result"]["isError"], false);
    assert_eq!(r[0]["result"]["structuredContent"]["echo"]["a"], 1);
    assert_eq!(r[1]["result"]["isError"], true);
    assert_eq!(r[1]["result"]["content"][0]["text"], "boom");
}

#[test]
fn protocol_errors_use_json_rpc_codes_and_never_end_the_session() {
    let r = run(concat!(
        "not json\n\n",
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"write_everything"}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":3,"method":"resources/list"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":4,"method":"ping"}"#,
        "\n",
    ));
    let codes: Vec<_> = r.iter().map(|m| m["error"]["code"].as_i64()).collect();
    assert_eq!(
        codes,
        [Some(-32700), Some(-32602), Some(-32602), Some(-32601), None]
    );
    assert_eq!(r[4]["id"], 4);
}

#[test]
fn cancellation_of_a_finished_or_unknown_request_is_accepted_silently() {
    let r = run(concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":99}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#,
        "\n",
    ));
    assert_eq!(r.len(), 2);
}

#[test]
fn the_adapter_exposes_no_write_surface() {
    let h = host();
    for m in [
        "resources/write",
        "tools/register",
        "prompts/get",
        "sampling/createMessage",
    ] {
        let r = handle(&h, &json!({"jsonrpc":"2.0","id":1,"method":m})).unwrap();
        assert_eq!(r["error"]["code"], -32601, "{m}");
    }
}

#[test]
fn a_line_that_is_not_utf8_gets_a_parse_error_and_the_session_continues() {
    let mut input = b"\xff\xfe not utf-8\n".to_vec();
    input.extend_from_slice(br#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#);
    input.push(b'\n');
    let mut out = Vec::new();
    serve(&host(), input.as_slice(), &mut out).unwrap();
    let r: Vec<Value> = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(r.len(), 2);
    assert_eq!(r[0]["error"]["code"], -32700);
    assert_eq!(r[1]["id"], 7);
}
