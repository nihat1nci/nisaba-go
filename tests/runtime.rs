//! M02 offline behavior. Adapts NEE test_context.py and test_hardening.py at f1b786ca.
use nisaba_core::{Budget, Config, Core, Error, ProjectId, Request, VERSION};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

fn project() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let base = Path::new(env!("CARGO_TARGET_TMPDIR"));
    fs::create_dir_all(base).unwrap();
    let path = base.join(format!(
        "Nisaba İğde 日本 {now} {}",
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).unwrap();
    path
}
fn call(cwd: &Path, args: &[&str], input: &[u8]) -> Output {
    // Avoid overlapping inherited pipe lifetimes on Windows. Keep negative
    // payload tests in-process and reserve children for the actual CLI boundary.
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = SERIAL.lock().unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_nisaba"));
    command.current_dir(cwd).args(args);
    if input.is_empty() {
        return command.output().unwrap();
    }
    let mut p = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    p.stdin.take().unwrap().write_all(input).unwrap();
    p.wait_with_output().unwrap()
}
fn ok(out: Output) -> Value {
    assert!(out.status.success(), "{out:?}");
    assert!(out.stderr.is_empty());
    serde_json::from_slice(&out.stdout).unwrap()
}
fn refused(out: Output) -> Value {
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    serde_json::from_slice(&out.stderr).unwrap()
}

#[test]
fn unicode_cwd_and_explicit_workspace_are_isolated() {
    let a = project();
    let b = project();
    let config = a.join("nisaba.toml");
    fs::write(
        &config,
        "schema=1\n[execution]\nmax_files=3\ntimeout_ms=5100\n",
    )
    .unwrap();
    let left = ok(call(&a, &["doctor"], b""));
    let right = ok(call(&b, &["doctor"], b""));
    let override_a = ok(call(
        &b,
        &["--workspace", a.to_str().unwrap(), "doctor"],
        b"",
    ));
    assert_eq!(left, override_a);
    assert_ne!(left["project_id"], right["project_id"]);
    assert_eq!(left["limits"]["max_files"], 3);
    assert_eq!(right["limits"]["max_files"], 12);
    assert_eq!(left["limits"]["timeout_ms"], 5100);
    assert!(!left.to_string().contains("Nisaba İğde"));
    let ready = ok(call(
        &b,
        &["readiness", "--workspace", a.to_str().unwrap()],
        b"",
    ));
    assert_eq!(
        ready,
        json!({"schema":1,"ready":true,"project_id":left["project_id"]})
    );
    assert_eq!(fs::read_dir(&a).unwrap().count(), 1);
    assert_eq!(fs::read_dir(&b).unwrap().count(), 0);
}

#[test]
fn version_and_readiness_do_not_imply_host_or_model_access() {
    let dir = project();
    for arg in ["version", "--version", "-V"] {
        let v = call(&dir, &[arg], b"");
        assert!(v.status.success() && v.stderr.is_empty());
        assert_eq!(
            String::from_utf8(v.stdout).unwrap().trim(),
            format!("nisaba {VERSION}")
        );
    }
    let doc = ok(call(&dir, &["doctor"], b""));
    assert_eq!(doc["version"], VERSION);
    assert_eq!(doc["runtime"], "rust");
    assert_eq!(doc["ready"], true);
    for cap in [
        "network",
        "project_execution",
        "telemetry",
        "python_required",
    ] {
        assert_eq!(doc[cap], false)
    }
    for host in [
        "native_delegation",
        "hermes",
        "python_ast",
        "claude_code",
        "gemini_cli",
        "codex_cloud",
        "codex_local",
    ] {
        assert_eq!(doc["capabilities"][host], "unsupported");
    }
    assert_eq!(doc["capabilities"]["mcp_stdio"], "supported");
    assert_eq!(doc["capabilities"]["maestro"], "supported");
    let eval = ok(call(&dir, &["evaluate"], b""));
    assert_eq!(eval["eligible"], true);
    assert_eq!(eval["cases"].as_array().unwrap().len(), 6);
}

#[test]
fn cli_is_closed_and_never_echoes_input_errors() {
    let dir = project();
    for args in [
        vec!["run", "SENSITIVE"],
        vec!["doctor", "--stdio"],
        vec!["plan", "--direct"],
        vec!["plan", "--compact"],
        vec!["mcp", "--direct", "--direct"],
        vec!["--workspace"],
        vec!["approve"],
        vec![],
    ] {
        let e = refused(call(&dir, &args, b""));
        assert_eq!(e, json!({"schema":1,"error":"invalid"}));
    }
    fs::write(dir.join("nisaba.toml"), "secret='SENSITIVE'").unwrap();
    let e = refused(call(&dir, &["mcp"], b""));
    assert_eq!(e["error"], "invalid");
    assert!(!e.to_string().contains("SENSITIVE"));
}

fn mcp_session(flags: &[&str], calls: &[(&str, Value)]) -> Vec<Value> {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/nee-mcp.json")).unwrap();
    let mut frames = fixture["requests"].as_array().unwrap()[..3].to_vec();
    for (i, (name, args)) in calls.iter().enumerate() {
        frames.push(json!({"jsonrpc":"2.0","id":3+i,"method":"tools/call",
                            "params":{"name":name,"arguments":args}}));
    }
    let input = frames.iter().map(|f| format!("{f}\n")).collect::<String>();
    let out = call(&project(), flags, input.as_bytes());
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    let rows = serde_json::Deserializer::from_slice(&out.stdout)
        .into_iter::<Value>()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(rows.len(), 2 + calls.len());
    rows
}

#[test]
fn direct_mcp_hides_and_refuses_maestro_without_granting_other_tools() {
    let args = json!({"id":"simple","revision":"r1","intent":"review","paths":["cart.py"]});
    let rows = mcp_session(
        &["mcp", "--stdio", "--direct", "--compact", "--context"],
        &[
            ("nisaba_plan", args.clone()),
            ("nisaba_simulate", args),
            ("nisaba_doctor", json!({})),
        ],
    );
    let listed = rows[1]["result"]["tools"].as_array().unwrap();
    assert_eq!(listed.len(), 4);
    for name in [
        "nisaba_doctor",
        "nisaba_evaluate",
        "nisaba_review",
        "nisaba_context",
    ] {
        assert!(listed.iter().any(|v| v["name"] == name));
    }
    assert_eq!(rows[2]["error"]["code"], -32602);
    assert_eq!(rows[3]["error"]["code"], -32602);
    assert_eq!(rows[4]["result"]["isError"], false);
}

#[test]
fn compact_mcp_preserves_waves_and_allows_a_full_plan() {
    let args = json!({"id":"complex","revision":"r1","intent":"review","paths":["a.py","b.py"]});
    let mut full = args.clone();
    full["compact"] = json!(false);
    let rows = mcp_session(
        &["mcp", "--compact"],
        &[("nisaba_plan", args), ("nisaba_plan", full)],
    );
    let plan = |i: usize| -> Value {
        serde_json::from_str(rows[i]["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    let (short, long) = (plan(2), plan(3));
    assert!(short.get("steps").is_none());
    assert_eq!(long["steps"].as_array().unwrap().len(), 5);
    assert_eq!(short["waves"], long["waves"]);
    assert!(short["waves"].is_array());
}

#[test]
fn inventory_validates_the_original_wire_contract() {
    let dir = project();
    let data = ok(call(&dir, &["inventory"], br#"{"apples":29,"pears":13}"#));
    assert_eq!(data, json!({"schema":1,"total":42}));
    let core = Core::open(&dir).unwrap();
    for payload in [
        r#"{"apples":1001,"pears":1}"#,
        r#"{"apples":0,"pears":1,"exec":true}"#,
        r#"{"apples":-2,"pears":4}"#,
        r#"{"apples":1,"apples":2,"pears":3}"#,
        r#"{"apples":1,"pears":false}"#,
    ] {
        assert_eq!(
            core.execute(Request::Inventory(payload.as_bytes()), &core.budget())
                .unwrap_err(),
            Error::Invalid
        );
    }
    fs::write(dir.join("nisaba.toml"), "[execution]\nmax_frame_bytes=4096").unwrap();
    assert_eq!(
        refused(call(&dir, &["inventory"], &[b' '; 4097]))["error"],
        "limit"
    );
}

#[test]
fn maestro_cli_is_read_only_until_opt_in_and_resumes_across_processes() {
    let dir = project();
    let payload = br#"{"id":"fixture-17","revision":"r3","intent":"review"}"#;
    let plan = ok(call(&dir, &["plan"], payload));
    assert_eq!(plan["waves"].as_array().unwrap().len(), 5);
    let preview = ok(call(&dir, &["simulate"], payload));
    assert_eq!(preview["state"], "completed");
    assert_eq!(preview["simulated"], true);
    assert_eq!(preview["persisted"], false);
    assert!(dir.read_dir().unwrap().next().is_none());
    for args in [
        &["mcp", "--checkpoint"],
        &["simulate", "--one-wave"],
        &["plan", "--checkpoint"],
    ] {
        assert_eq!(refused(call(&dir, args, b""))["error"], "invalid");
    }
    let paused = ok(call(
        &dir,
        &["simulate", "--checkpoint", "--one-wave"],
        payload,
    ));
    assert_eq!(paused["state"], "paused");
    assert_eq!(paused["snapshot"]["job_id"], plan["job_id"]);
    let done = ok(call(&dir, &["resume"], payload));
    assert_eq!(done["state"], "completed");
    assert_eq!(done["snapshot"]["usage"]["steps"], 5);
    assert_eq!(ok(call(&dir, &["resume"], payload)), done);
}

#[test]
fn strict_inventory_rejects_positional_fields() {
    let core = Core::open(&project()).unwrap();
    for payload in ["[2,3]", " \n[0,0]"] {
        assert_eq!(
            core.execute(Request::Inventory(payload.as_bytes()), &core.budget())
                .unwrap_err(),
            Error::Invalid
        );
    }
}

#[test]
fn timeout_and_cancellation_are_per_request() {
    let core = Core::open(&project()).unwrap();
    let expired = Budget::new(Duration::ZERO);
    assert_eq!(
        core.execute(Request::Readiness, &expired).unwrap_err(),
        Error::Timeout
    );
    let first = core.budget();
    first.clone().cancel();
    assert_eq!(
        core.execute(Request::Evaluate, &first).unwrap_err(),
        Error::Cancelled
    );
    assert!(core.execute(Request::Readiness, &core.budget()).is_ok());
}

#[test]
fn deny_invalid_project_scopes_and_linked_config() {
    let dir = project();
    for path in [
        Path::new("."),
        Path::new("untrusted"),
        Path::new(r"\\server\dir"),
        Path::new("//server/dir"),
        Path::new(r"\\?\C:\data"),
        Path::new(r"C:file"),
    ] {
        assert_eq!(Core::open(path).unwrap_err(), Error::Denied);
    }
    assert_eq!(Core::open(&dir.join("..")).unwrap_err(), Error::Denied);
    let config = dir.join("nisaba.toml");
    fs::write(dir.join("another"), "").unwrap();
    fs::hard_link(dir.join("another"), &config).unwrap();
    assert_eq!(Core::open(&dir).unwrap_err(), Error::Denied);
    assert_eq!(Core::open(&config).unwrap_err(), Error::Denied);
    let oversized = project();
    fs::write(oversized.join("nisaba.toml"), [b' '; 4097]).unwrap();
    assert_eq!(Core::open(&oversized).unwrap_err(), Error::Limit);
    assert!(ProjectId::try_from("a".repeat(32)).is_ok());
    assert!(ProjectId::try_from("A".repeat(32)).is_err());
}

#[test]
fn config_refuses_elevations_and_out_of_bounds_limits() {
    for s in [
        "schema=0",
        "schema=2",
        "schema=true",
        "[security]\nrequire_write_approval=false",
        "[security]\nnetwork='allow'",
        "[security]\nnetwork='deny'\nnetwork='deny'",
        "[execution]\ntimeout_ms=0",
        "[execution]\ntimeout_ms=30001",
        "[execution]\nmax_files=13",
        "[execution]\nmax_files=0",
        "[execution]\nmax_frame_bytes=4095",
        "[execution]\nmax_frame_bytes=65537",
    ] {
        assert!(Config::parse(s.as_bytes()).is_err(), "{s}");
    }
}

#[cfg(windows)]
#[test]
fn windows_names_and_exclusive_file_lock_fail_closed() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = project();
    for name in [
        "trailing.",
        "ending ",
        "cfg:stream",
        "AUX",
        "con.txt",
        "COM1",
        "prn",
    ] {
        assert_eq!(Core::open(&dir.join(name)).unwrap_err(), Error::Denied);
    }
    let config = dir.join("nisaba.toml");
    let _held = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .share_mode(0)
        .open(config)
        .unwrap();
    assert!(matches!(
        Core::open(&dir),
        Err(Error::Denied | Error::Storage)
    ));
}

#[cfg(unix)]
#[test]
fn posix_links_and_foreign_paths_are_rejected() {
    use std::os::unix::fs::symlink;
    let a = project();
    let b = project();
    symlink(&b, a.join("linked")).unwrap();
    assert_eq!(Core::open(&a.join("linked")).unwrap_err(), Error::Denied);
    fs::write(b.join("data"), "").unwrap();
    symlink(b.join("data"), a.join("nisaba.toml")).unwrap();
    assert_eq!(Core::open(&a).unwrap_err(), Error::Denied);
    assert!(Core::open(Path::new(r"C:\Windows")).is_err());
}
