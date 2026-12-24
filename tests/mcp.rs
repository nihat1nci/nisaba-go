//! NEE test_mcp.py and the unchanged M01 golden fixture, f1b786ca, Apache-2.0.
use nisaba_core::{Core, Error, VERSION, mcp};
use serde_json::{Value, json};
use std::{
    io::{Cursor, Write},
    path::Path,
    process::{Command, Stdio},
};

fn core() -> Core {
    Core::open(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap()
}
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/nee-mcp.json")).unwrap()
}
fn lines(messages: &[Value]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for item in messages {
        serde_json::to_writer(&mut bytes, item).unwrap();
        bytes.push(b'\n');
    }
    bytes
}
fn responses(data: &[u8]) -> Vec<Value> {
    std::str::from_utf8(data)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}
fn exchange(messages: &[Value]) -> Vec<Value> {
    let mut out = Vec::new();
    mcp::serve(&core(), Cursor::new(lines(messages)), &mut out).unwrap();
    responses(&out)
}
fn ready() -> Vec<Value> {
    fixture()["requests"].as_array().unwrap()[..2].to_vec()
}
fn call(id: usize, name: &str, args: Value) -> Value {
    json!({"jsonrpc":"2.0","method":"tools/call","id":id,"params":{"name":name,"arguments":args}})
}

#[test]
fn archived_stdio_round_trip_matches_except_documented_metadata() {
    let fixture = fixture();
    let mut p = Command::new(env!("CARGO_BIN_EXE_nisaba"))
        .args(["mcp", "--stdio"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    p.stdin
        .take()
        .unwrap()
        .write_all(&lines(fixture["requests"].as_array().unwrap()))
        .unwrap();
    let out = p.wait_with_output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    let mut actual = responses(&out.stdout);
    let mut golden = fixture["replies"].as_array().unwrap().clone();
    assert_eq!(actual.len(), golden.len());
    let tools = actual[1]["result"]["tools"].as_array_mut().unwrap();
    assert_eq!(tools.len(), 5);
    assert_eq!(tools[3]["name"], "nisaba_plan");
    assert_eq!(tools[4]["name"], "nisaba_simulate");
    tools.truncate(3);
    golden[0]["result"]["serverInfo"]["version"] = json!(VERSION);
    for i in [0, 1] {
        let desc = &actual[1]["result"]["tools"][i]["description"];
        assert!(!desc.as_str().unwrap().is_empty());
        golden[1]["result"]["tools"][i]["description"] = desc.clone();
    }
    // Keep the archived M01 contract intact except for the added validation hints.
    let files = &mut actual[1]["result"]["tools"][1]["inputSchema"]["properties"]["files"];
    let labels = files
        .as_object_mut()
        .unwrap()
        .remove("propertyNames")
        .unwrap();
    assert_eq!(labels["maxLength"], 160);
    assert!(labels["pattern"].as_str().unwrap().ends_with(r"\.py$"));
    let snippet = files["additionalProperties"].as_object_mut().unwrap();
    assert_eq!(snippet.remove("x-maxUtf8Bytes"), Some(json!(8192)));
    assert!(
        snippet
            .remove("description")
            .unwrap()
            .as_str()
            .unwrap()
            .contains("UTF-8")
    );
    assert_eq!(
        snippet.remove("allOf").unwrap()[0]["then"]["maxLength"],
        4096
    );
    for item in &mut actual[2..4] {
        let text = &mut item["result"]["content"][0]["text"];
        *text = serde_json::from_str(text.as_str().unwrap()).unwrap();
    }
    assert_eq!(actual, golden);
}

#[test]
fn lifecycle_is_ordered_and_version_negotiation_is_bounded() {
    for protocol in [
        "2025-11-25",
        "2025-06-18",
        "2025-03-26",
        "2024-11-05",
        "future",
    ] {
        let mut hs = ready();
        hs[0]["params"]["protocolVersion"] = json!(protocol);
        let ping = json!({"jsonrpc":"2.0","method":"ping","id":"p"});
        let doctor = call(44, "nisaba_doctor", json!({}));
        let r = exchange(&[
            ping,
            hs[1].clone(),
            call(10, "nisaba_doctor", json!({})),
            hs[0].clone(),
            call(11, "nisaba_doctor", json!({})),
            hs[1].clone(),
            hs[0].clone(),
            doctor,
        ]);
        assert_eq!(r.len(), 6);
        assert_eq!(r[0]["result"], json!({}));
        assert_eq!(r[1]["error"]["code"], -32600);
        assert_eq!(
            r[2]["result"]["protocolVersion"],
            if protocol == "future" {
                "2025-11-25"
            } else {
                protocol
            }
        );
        assert_eq!(r[3]["error"]["code"], -32600);
        assert_eq!(r[4]["error"]["code"], -32600);
        let report: Value =
            serde_json::from_str(r[5]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(report["network"], false);
    }
}

#[test]
fn review_limits_apply_to_utf8_bytes_and_relative_python_labels() {
    let mut msgs = ready();
    let cases = [
        ("pkg/a.py", ".".repeat(8192), false),
        ("a.py", "ğ".repeat(4096), false),
        ("a.py", "ğ".repeat(4100), true),
        ("a.py", "ğ".repeat(4095) + "ab", false),
        ("a.py", "ğ".repeat(4095) + "abc", true),
        ("a.js", "pass".into(), true),
    ];
    for (i, (label, code, _)) in cases.iter().enumerate() {
        msgs.push(call(
            10 + i,
            "nisaba_review",
            json!({"objective":"inspect","files":{(*label):code}}),
        ));
    }
    let replies = exchange(&msgs);
    assert_eq!(replies.len(), cases.len() + 1);
    for (reply, (_, _, refused)) in replies[1..].iter().zip(cases) {
        assert_eq!(reply["result"]["isError"], refused);
    }
}

#[test]
fn data_cannot_grant_authority_or_read_local_paths() {
    let mut msgs = ready();
    let denied = [
        json!({"../x.py":"pass"}),
        json!({"C:/x.py":"pass"}),
        json!({"x.py":"password='SENSITIVE'"}),
        json!({"x.py":"pass","X.py":"pass"}),
        json!({"x.py":"x".repeat(8193)}),
        json!({}),
        json!({"x.py":1}),
        json!({"a\\b.py":"pass"}),
        json!({"nul.py":"pass"}),
        json!({"x.py":"a\u{0000}b"}),
        json!({"vendor/x.py":"pass"}),
        json!({"ab.py":"a".repeat(32)}),
    ];
    let n = denied.len();
    for (i, files) in denied.into_iter().enumerate() {
        msgs.push(call(
            10 + i,
            "nisaba_review",
            json!({"objective":"inspect","files":files}),
        ));
    }
    msgs.push(call(40, "nisaba_doctor", json!({"workspace":"SENSITIVE"})));
    msgs.push(call(
        41,
        "nisaba_review",
        json!({"objective":"inspect","files":{"x.py":"pass"},"network":true}),
    ));
    msgs.push(call(42, "nisaba_review", json!([])));
    msgs.push(call(43, "approve", json!({})));
    msgs.push(call(44,"nisaba_review",json!({"objective":"test award","files":{
        "level.py":"raise Exception('SENSITIVE')\n","test_award.py":"def test_award(): pass","bad.py":"x = "}})));
    let r = exchange(&msgs);
    assert!(!format!("{r:?}").contains("SENSITIVE"));
    for item in &r[1..n + 3] {
        assert_eq!(item["result"]["isError"], true)
    }
    for item in &r[n + 3..n + 5] {
        assert_eq!(item["error"]["code"], -32602)
    }
    let v: Value =
        serde_json::from_str(r[n + 5]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(v["execution"], false);
    assert_eq!(v["ranked"][0]["label"], "test_award.py");
    assert_eq!(v["ranked"][0]["test_definitions"], 1);
    assert_eq!(v["ranked"][1]["syntax_error_line"], 1);
}

#[test]
fn maestro_mcp_matches_cli_contract_and_cannot_grant_or_persist() {
    let mut msgs = ready();
    let input = json!({"id":"demo","revision":"r1","intent":"review"});
    msgs.push(call(11, "nisaba_plan", input.clone()));
    msgs.push(call(12, "nisaba_simulate", input.clone()));
    for key in ["checkpoint", "host", "approve", "command", "workspace"] {
        let mut forged = input.clone();
        forged[key] = json!("untrusted");
        msgs.push(call(20 + msgs.len(), "nisaba_simulate", forged));
    }
    let responses = exchange(&msgs);
    let body = |i: usize| {
        serde_json::from_str::<Value>(
            responses[i]["result"]["content"][0]["text"]
                .as_str()
                .unwrap(),
        )
        .unwrap()
    };
    let plan = body(1);
    let report = body(2);
    assert_eq!(plan["job_id"], report["snapshot"]["job_id"]);
    assert_eq!(report["state"], "completed");
    assert_eq!(report["snapshot"]["usage"]["agent_calls"], 0);
    assert_eq!(report["simulated"], true);
    assert_eq!(report["persisted"], false);
    for r in &responses[3..] {
        assert_eq!(r["result"]["isError"], true)
    }
}

#[test]
fn compact_plan_keeps_identity_schedule_and_safety_gates() {
    let mut msgs = ready();
    let mut task = json!({"id":"demo","revision":"r1","intent":"change","paths":["app.py"]});
    msgs.push(call(10, "nisaba_plan", task.clone()));
    task["compact"] = json!(true);
    msgs.push(call(11, "nisaba_plan", task.clone()));
    msgs.push(call(12, "nisaba_simulate", task.clone()));
    task["compact"] = json!("true");
    msgs.push(call(13, "nisaba_plan", task));
    let replies = exchange(&msgs);
    let text = |i: usize| replies[i]["result"]["content"][0]["text"].as_str().unwrap();
    let full: Value = serde_json::from_str(text(1)).unwrap();
    let brief: Value = serde_json::from_str(text(2)).unwrap();
    assert!(text(2).len() < text(1).len());
    for field in ["job_id", "binding", "intent", "waves", "limits", "reason"] {
        assert_eq!(brief[field], full[field]);
    }
    assert_eq!(brief["requires_approval"], json!(["build_fix"]));
    assert_eq!(brief["unsupported"], json!(["build_fix"]));
    assert!(brief.get("steps").is_none());
    for reply in &replies[3..] {
        assert_eq!(reply["result"]["isError"], true);
    }
}

#[test]
fn compact_context_returns_the_exact_packet_without_receipt() {
    let mut msgs = ready();
    msgs.push(json!({"id":9,"jsonrpc":"2.0","method":"tools/list"}));
    let mut req = json!({
        "task":{"id":"demo","revision":"r1","intent":"inspect","paths":["app.py","misc.py"]},
        "files":{"app.py":"def total(): return 1","misc.py":"def draw(): pass"},
        "messages":[{"role":"user","text":"Preserve Unicode ✓"}],"objective":"total",
        "window_tokens":64000,"output_tokens":512,"optional":["misc.py"]
    });
    msgs.push(call(10, "nisaba_context", req.clone()));
    req["compact"] = json!(true);
    msgs.push(call(11, "nisaba_context", req.clone()));
    req["compact"] = Value::Null;
    msgs.push(call(12, "nisaba_context", req));
    let mut out = Vec::new();
    mcp::serve(&core().with_context(), Cursor::new(lines(&msgs)), &mut out).unwrap();
    let replies = responses(&out);
    let tools = replies[1]["result"]["tools"].as_array().unwrap();
    for tool in tools {
        let schema = &tool["inputSchema"];
        let compact = &schema["properties"]["compact"];
        if tool["name"] == "nisaba_plan" || tool["name"] == "nisaba_context" {
            assert_eq!(compact, &json!({"type":"boolean","default":false}));
        } else {
            assert!(compact.is_null());
        }
        if tool["name"] == "nisaba_context" {
            assert_eq!(schema["properties"]["mode"]["default"], "select");
            assert!(
                !schema["required"]
                    .as_array()
                    .unwrap()
                    .contains(&json!("mode"))
            );
        }
    }
    let text = |i: usize| replies[i]["result"]["content"][0]["text"].as_str().unwrap();
    let receipt: Value = serde_json::from_str(text(2)).unwrap();
    assert_eq!(receipt["mode"], "select");
    assert_eq!(receipt["omitted_files"], 1);
    assert_eq!(receipt["context"], text(3));
    assert!(text(3).len() < text(2).len());
    assert_eq!(replies[4]["result"]["isError"], true);
}

#[test]
fn strict_envelopes_require_named_fields() {
    let bad = json!(["2.0", "ping", 7, {}]);
    let good = json!({"jsonrpc":"2.0","method":"ping","id":8});
    let replies = exchange(&[bad, good]);
    assert_eq!(replies[0]["error"]["code"], -32600);
    assert!(replies[0]["id"].is_null());
    assert_eq!(replies[1]["id"], 8);
}

#[test]
fn malformed_frames_never_poison_the_next_request() {
    let mut data = Vec::new();
    for bad in [
        &b"{\"id\":0,\"id\":1}"[..],
        b"{\"x\":{\"id\":0,\"\\u0069d\":1}}",
        b"{\"key\":NaN}",
        b"bad",
        b"\xff",
    ] {
        data.extend_from_slice(bad);
        data.push(b'\n')
    }
    data.extend_from_slice(&lines(&[
        json!({"jsonrpc":"2.0","id":null,"method":"ping"}),
        json!({"jsonrpc":"2.0","id":false,"method":"ping"}),
        json!({"jsonrpc":"2.0","id":2,"method":"ping","result":{}}),
        json!({"jsonrpc":"2.0","id":3,"method":"initialize","params":{}}),
        json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":0}}),
        json!({"jsonrpc":"2.0","method":"tools/call"}),
        json!({"jsonrpc":"2.0","id":4,"method":"ping"}),
    ]));
    let mut output = vec![];
    mcp::serve(&core(), Cursor::new(data), &mut output).unwrap();
    let r = responses(&output);
    assert_eq!(r.len(), 10);
    for i in &r[..5] {
        assert_eq!(i["error"]["code"], -32700)
    }
    for i in &r[5..8] {
        assert_eq!(i["error"]["code"], -32600)
    }
    assert_eq!(r[8]["error"]["code"], -32602);
    assert_eq!(r[9], json!({"id":4,"jsonrpc":"2.0","result":{}}));
}

#[test]
fn oversized_or_unterminated_input_is_bounded() {
    let mut out = Vec::new();
    assert_eq!(
        mcp::serve(&core(), Cursor::new(vec![b'a'; 65537]), &mut out),
        Err(Error::Limit)
    );
    assert!(out.is_empty());
    assert_eq!(
        mcp::serve(&core(), Cursor::new(Vec::<u8>::new()), &mut out),
        Ok(())
    );
}
