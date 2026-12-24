//! NEE f1b786ca compat/python/test_optimizer.py, tests/test_graph.py and
//! files.rs hardening cases (Apache-2.0), adapted to the scoped Rust core.
use nisaba_core::{Core, Error, Result};
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

struct Workspace(PathBuf);
impl Workspace {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "nisaba-repo-{}-{}-İş",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
    fn put(&self, name: &str, bytes: impl AsRef<[u8]>) {
        let p = self.0.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }
    fn core(&self) -> Core {
        Core::open(&self.0).unwrap().with_repo(None).unwrap()
    }
}
impl Drop for Workspace {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn ask(c: &Core, args: Value) -> Result<Value> {
    c.repository(&serde_json::to_vec(&args)?, &c.budget())
}
fn scan(c: &Core) -> Value {
    ask(c, json!({"op":"scan","query":"ledger"})).unwrap()
}
#[test]
fn opt_in_only_no_workspace_override_or_implicit_git() {
    let w = Workspace::new();
    let raw = Core::open(&w.0).unwrap();
    let q = json!({"op":"scan","query":"ledger"});
    assert_eq!(ask(&raw, q.clone()), Err(Error::Denied));
    let core = w.core();
    for field in ["root", "git_bin", "workspace", "paths", "command"] {
        let mut v = q.clone();
        v[field] = json!("../other");
        assert_eq!(ask(&core, v), Err(Error::Invalid));
    }
    assert_eq!(
        ask(&core, json!({"op":"clear","extra":true})),
        Err(Error::Invalid)
    );
    assert_eq!(
        ask(&core, json!({"op":"scan","query":"x","git":true})),
        Err(Error::Denied)
    );
    assert_eq!(
        core.repository(br#"{"op":"clear","op":"clear"}"#, &core.budget()),
        Err(Error::Invalid)
    );
    assert!(core.with_repo(Some(w.0.clone())).is_err());
}
#[test]
fn keys_same_length_edits_scope_refresh_revision_and_deletion() {
    let a = Workspace::new();
    let b = Workspace::new();
    for dir in [&a, &b] {
        dir.put("a.py", "def ledger(): pass");
        dir.put("b.py", "def other(): pass");
    }
    let (c, d) = (a.core(), b.core());
    let first = scan(&c);
    assert_eq!(first["cache"]["misses"], 2);
    assert_eq!(scan(&c)["cache"]["hits"], 2);
    assert_eq!(scan(&d), first);
    a.put("a.py", "def export(): pass");
    let edit = scan(&c);
    assert_eq!(edit["cache"]["hits"], 1);
    assert_ne!(edit["files"], first["files"]);
    assert_eq!(scan(&d)["files"], first["files"]);
    for opts in [
        json!({"revision":"v2"}),
        json!({"limit":1}),
        json!({"cache":"refresh"}),
        json!({"cache":"off"}),
        json!({"query":"export"}),
    ] {
        let mut request = json!({"op":"scan","query":"ledger"});
        request
            .as_object_mut()
            .unwrap()
            .extend(opts.as_object().unwrap().clone());
        assert_eq!(ask(&c, request).unwrap()["cache"]["hits"], 0);
    }
    scan(&c);
    a.put(".gitignore", "b.py\n");
    assert_eq!(scan(&c)["cache"]["hits"], 0);
    assert_eq!(scan(&c)["indexed"], 1);
    fs::remove_file(a.0.join("a.py")).unwrap();
    assert_eq!(scan(&c)["indexed"], 0);
    a.put("a.py", "def export(): pass");
    assert_eq!(scan(&c)["cache"]["hits"], 0);
    assert_eq!(ask(&c, json!({"op":"clear"})).unwrap()["cleared"], true);
    assert_eq!(scan(&c)["cache"]["hits"], 0);
    assert_eq!(scan(&d)["cache"]["hits"], 2);
}
#[test]
fn coverage_warning_tracks_exclusions_even_on_cache_hits() {
    let w = Workspace::new();
    w.put("ledger.py", "def ledger(): pass");
    w.put("other.py", "pass");
    let c = w.core();
    let request = json!({"op":"scan", "query":"ledger", "limit":1});
    let run = || ask(&c, request.clone()).unwrap();
    let first = run();
    assert_eq!(first["indexed"], 2);
    assert!(first["coverage_warning"].is_null());

    w.put("auth.py", "def hidden_marker(): pass");
    let filtered = run();
    assert_eq!(filtered["cache"]["hits"], 2);
    assert_eq!(filtered["indexed"], 2);
    assert_eq!(filtered["files"], first["files"]);
    assert!(filtered["coverage_warning"].is_string());
    assert!(!filtered.to_string().contains("auth.py"));
    assert!(!filtered.to_string().contains("hidden_marker"));
    fs::remove_file(w.0.join("auth.py")).unwrap();
    assert!(run()["coverage_warning"].is_null());

    w.put("other.py", "api_key = 'private_marker'");
    let redacted = run();
    assert_eq!(redacted["indexed"], 1);
    assert_eq!(redacted["coverage_warning"], filtered["coverage_warning"]);
    assert!(!redacted.to_string().contains("other.py"));
    assert!(!redacted.to_string().contains("private_marker"));
}
#[test]
fn rust_definitions_outrank_imports_and_repeated_uses() {
    let w = Workspace::new();
    w.put(
        "src/ledger.rs",
        "use std::io;\npub(crate) async fn load_ledger() {}",
    );
    w.put("src/api.rs", "use crate::ledger::load_ledger;");
    w.put("src/bridge.rs", "mod ledger;");
    w.put(
        "src/view.rs",
        "fn show() {\n    ledger::read();\n".repeat(8),
    );
    w.put("src/model.rs", "pub struct LedgerEntry;");
    w.put("src/unrelated.rs", "// load_ledger\npub fn new() {}");
    let c = w.core();
    let request = json!({"op":"scan", "query":"load_ledger in Rust"});
    let first = ask(&c, request.clone()).unwrap();
    let files = first["files"].as_array().unwrap();
    assert_eq!(files[0]["path"], "src/ledger.rs");
    assert_eq!(files[0]["context"]["line"], 2);
    assert_eq!(files[1]["path"], "src/api.rs");
    let score = |path: &str| {
        files.iter().find(|f| f["path"] == path).unwrap()["context"]["score"]
            .as_u64()
            .unwrap()
    };
    assert!(score("src/ledger.rs") > score("src/api.rs"));
    assert!(score("src/model.rs") > score("src/view.rs"));
    assert_eq!(score("src/bridge.rs"), score("src/view.rs"));
    assert_eq!(score("src/unrelated.rs"), 0);
    assert!(first.get("excerpts").is_none() && first.get("locations").is_none());
    assert!(!first.to_string().contains("use std::io"));
    let warm = ask(&c, request).unwrap();
    assert_eq!(warm["files"], first["files"]);
    assert_eq!(warm["cache"]["hits"], 6);
}

#[test]
fn nested_ignores_links_binary_secrets_and_unicode() {
    let w = Workspace::new();
    w.put(
        ".gitignore",
        "**/extra.py\noutbox/\n/root.py\n*.tmp.py\n!extra.py\n",
    );
    w.put("src/.gitignore", "priv?te.py\n");
    w.put("src/.nisabaignore", "experimental/\n");
    w.put("src/.ignore", "legacy.py\n");
    for p in [
        "src/private.py",
        "src/extra.py",
        "extra.py",
        "src/legacy.py",
        "src/experimental/b.py",
        "outbox/a.py",
        "file.tmp.py",
        "node_modules/lib.py",
        "target/app.rs",
        "dist/b.py",
        "root.py",
        "secrets.py",
        ".env.py",
        "api-key.rs",
        "a.exe",
    ] {
        w.put(p, "raise Exception()");
    }
    w.put("raw.rs", b"\x7fELF\0");
    w.put("malformed.py", [255, 255]);
    w.put("key.py", "def helper():pass");
    w.put("sensitive.py", "api_key = 'private_marker'");
    w.put("long.rs", vec![b'x'; 262145]);
    w.put("src/Ödeme 日本.py", "def ödeme(): pass");
    w.put("src/root.py", "def ledger(): pass");
    w.put("link.py", "def ledger(): pass");
    fs::hard_link(w.0.join("link.py"), w.0.join("linked.py")).unwrap();
    let c = w.core();
    let r = scan(&c);
    assert_eq!(r["indexed"], 2, "{r}");
    assert_eq!(r["files"][0]["path"], "src/root.py");
    assert_eq!(r["files"][1]["path"], "src/Ödeme 日本.py");
    assert!(!r.to_string().contains("private_marker"));
    w.put("src/.gitignore", "[a-z].py\n");
    assert_eq!(
        ask(&c, json!({"op":"scan","query":"x"})),
        Err(Error::Unsupported)
    );
}
#[test]
fn cancellation_failure_and_recovery_preserve_previous_generation() {
    let w = Workspace::new();
    w.put("x.rs", "pub fn ledger() {}");
    let c = w.core();
    assert_eq!(scan(&c)["files"][0]["context"]["line"], 1);
    let b = c.budget();
    b.cancel();
    assert_eq!(c.repository(b"{}", &b), Err(Error::Cancelled));
    w.put(".ignore", vec![b' '; 8193]);
    assert_eq!(
        ask(&c, json!({"op":"scan","query":"ledger"})),
        Err(Error::Limit)
    );
    fs::remove_file(w.0.join(".ignore")).unwrap();
    assert_eq!(scan(&c)["cache"]["hits"], 1);
    w.put("nisaba.toml", "[execution]\nmax_files=1");
    assert_eq!(
        ask(&c, json!({"op":"scan","query":"ledger"})),
        Err(Error::Conflict)
    );
    assert_eq!(
        ask(&w.core(), json!({"op":"scan","query":"x","limit":2})),
        Err(Error::Invalid)
    );
}
#[test]
fn relevance_beats_incidental_mentions_and_ties_are_stable() {
    let w = Workspace::new();
    w.put("z.py", "def ledger(): pass");
    w.put("tests/test_z.py", "def test_ledger(): pass");
    w.put("a.py", "ledger()");
    w.put("tests/zz.rs", "fn ledger() {}");
    w.put("b.ts", "export function irrelevant() {}");
    let c = w.core();
    let r = scan(&c);
    assert_eq!(r["files"][0]["path"], "z.py");
    assert_eq!(r["files"][1]["path"], "tests/test_z.py");
    assert_eq!(r["files"][2]["path"], "tests/zz.rs");
    assert_eq!(r["files"][3]["path"], "a.py");
    assert_eq!(r["files"], scan(&c)["files"]);
}
#[cfg(unix)]
#[test]
fn symlink_directory_and_file_are_excluded() {
    use std::os::unix::fs::symlink;
    let w = Workspace::new();
    let other = Workspace::new();
    other.put("outside.py", "def ledger(): pass");
    symlink(&other.0, w.0.join("other")).unwrap();
    symlink(other.0.join("outside.py"), w.0.join("inside.py")).unwrap();
    assert_eq!(scan(&w.core())["indexed"], 0);
}

#[test]
fn depth_and_source_limits_fail_without_partial_results() {
    let w = Workspace::new();
    let c = w.core();
    w.put("a/b/c/d/e/f/g/h/i/j/k.py", "pass");
    assert_eq!(
        ask(&c, json!({"op":"scan","query":"ledger"})),
        Err(Error::Limit)
    );
    let w = Workspace::new();
    let c = w.core();
    for i in 0..33 {
        w.put(&format!("{i}.rs"), vec![b'x'; 262144]);
    }
    assert_eq!(
        ask(&c, json!({"op":"scan","query":"ledger"})),
        Err(Error::Limit)
    );
}

#[cfg(windows)]
#[test]
fn junction_swap_cannot_reuse_previous_evidence() {
    let w = Workspace::new();
    let outside = Workspace::new();
    w.put("src/a.py", "def ledger():pass");
    let core = w.core();
    assert_eq!(scan(&core)["indexed"], 1);
    outside.put("a.py", "def ledger():pass");
    let link = w.0.join("src");
    fs::rename(&link, w.0.join(".old")).unwrap();
    let ps = PathBuf::from(std::env::var_os("SystemRoot").unwrap())
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    assert!(std::process::Command::new(ps)
        .args(["-NoProfile","-NonInteractive","-Command","$ErrorActionPreference='Stop'; New-Item -ItemType Junction -Path $env:NISABA_TEST_LINK -Target $env:NISABA_TEST_TARGET | Out-Null"])
        .env("NISABA_TEST_LINK",&link).env("NISABA_TEST_TARGET",&outside.0)
        .status().unwrap().success());
    let r = scan(&core);
    fs::remove_dir(&link).unwrap();
    assert_eq!(r["indexed"], 0);
    assert_eq!(r["cache"]["hits"], 0);
}
