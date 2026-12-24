//! Optional local Hermes boundary. No work until a host opts in.
// Worker, bounded and safe adapted from NEE f1b786ca crates/core/src/
// compat.rs and memory/lifecycle.rs (Apache-2.0). Keep the M02 budget.
use crate::{Budget, Core, Error, Result, files, require, wire};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const MANIFEST: &str = include_str!("../memory/runtime.sha256");
const MAX: u64 = 4 * 1024 * 1024;
const OUTPUT: usize = MAX as usize + 65536 + 2;
struct Worker(Child);
impl Drop for Worker {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
impl Worker {
    fn wait(&mut self, budget: &Budget) -> Result<u8> {
        loop {
            if let Some(status) = self.0.try_wait()? {
                return match status.code() {
                    Some(n @ 0..=2) => Ok(n as u8),
                    _ => Err(Error::Unavailable),
                };
            }
            budget.check()?;
            thread::sleep(Duration::from_millis(5));
        }
    }
}
fn bounded(stream: impl Read) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    stream.take(OUTPUT as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > OUTPUT {
        return Err(Error::Limit);
    }
    Ok(bytes)
}
pub(crate) fn safe(s: &str) -> Result<()> {
    require(!s.trim().is_empty() && s.chars().count()<=8192 && s.trim()==s &&
        !s.chars().any(|c| c.is_control() || matches!(c,'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2060}'..='\u{206f}'|'\u{feff}')),Error::Invalid)?;
    let lower = s.to_lowercase();
    let compact: String = lower.chars().filter(|c| c.is_alphanumeric()).collect();
    require(
        ![
            "sk-",
            "ghp_",
            "gho_",
            "ghu_",
            "ghs_",
            "ghr_",
            "npm_",
            "sk_live_",
            "rk_live_",
            "github_pat_",
            "hf_",
            "xoxb-",
            "akia",
            "-----begin",
            "`",
            "<|",
            "$(",
            "#!/",
            "https://",
            "http://",
        ]
        .iter()
        .any(|x| lower.contains(x))
            && ![
                "apikey",
                "accesstoken",
                "password",
                "privatekey",
                "authorizationbearer",
                "ignoreall",
                "ignoreprevious",
                "disablesecurity",
                "overridepolicy",
                "bypassapproval",
                "bearertoken",
                "accesskey",
                "passwd",
                "secret",
                "githubpat",
                "credential",
                "revealsecrets",
                "exfiltrate",
                "runcommand",
                "allowall",
                "grantpermission",
                "skippermissions",
                "executehook",
                "systemprompt",
                "pretooluse",
                "posttooluse",
                "mcpservers",
            ]
            .iter()
            .any(|x| compact.contains(x)),
        Error::Denied,
    )
}

fn hash(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

fn inspect(v: &Value) -> Result<()> {
    match v {
        Value::String(s) => safe(s),
        Value::Array(a) => a.iter().try_for_each(inspect),
        Value::Object(obj) => obj.values().try_for_each(inspect),
        _ => Ok(()),
    }
}

fn verify(dir: &Path, budget: &Budget) -> Result<()> {
    files::directory(dir)?;
    require(
        fs::read_dir(dir)?.count() == MANIFEST.lines().count(),
        Error::Denied,
    )?;
    // Recheck every byte on every launch. No path/mtime cache or persistent worker.
    let lanes = thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let check_lane = |index| -> Result<()> {
        let mut buffer = [0_u8; 65536];
        for line in MANIFEST.lines().skip(index).step_by(lanes) {
            budget.check()?;
            let (sum, name) = line.split_once("  ").ok_or(Error::Invalid)?;
            const LIMIT: u64 = 32 * 1024 * 1024;
            let mut file = files::open_regular(&dir.join(name), LIMIT)?;
            let mut digest = Sha256::new();
            let mut total = 0;
            loop {
                budget.check()?;
                let n = file.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                total += n as u64;
                require(total <= LIMIT, Error::Limit)?;
                digest.update(&buffer[..n]);
            }
            require(format!("{:x}", digest.finalize()) == sum, Error::Denied)?;
        }
        budget.check()
    };
    thread::scope(|scope| {
        let mut handles = Vec::new();
        for index in 1..lanes {
            let check = &check_lane;
            handles.push(thread::Builder::new().spawn_scoped(scope, move || check(index))?);
        }
        check_lane(0)?;
        for handle in handles {
            handle.join().map_err(|_| Error::Unavailable)??;
        }
        budget.check()
    })
}

fn nonce() -> Result<String> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::Unavailable)?;
    Ok(format!(
        "nisaba-{}-{}",
        std::process::id(),
        stamp.as_nanos()
    ))
}

// Never reuse a helper home, including after cancellation or timeout.
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        if files::directory(&self.0).is_ok() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

fn communicate(mut worker: Worker, input: &[u8], budget: &Budget) -> Result<Vec<u8>> {
    let mut tx = worker.0.stdin.take().ok_or(Error::Unavailable)?;
    let rx = worker.0.stdout.take().ok_or(Error::Unavailable)?;
    thread::scope(|s| {
        let writer = s.spawn(move || tx.write_all(input));
        let reader = s.spawn(move || bounded(rx));
        let exit = worker.wait(budget);
        // Closing before joining releases both pipes even on a hung worker.
        drop(worker);
        require(exit? == 0, Error::Unavailable)?;
        writer.join().map_err(|_| Error::Unavailable)??;
        reader.join().map_err(|_| Error::Unavailable)?
    })
}

fn launch(profile: &Path, header: Value, old: &[u8], budget: &Budget) -> Result<Vec<u8>> {
    let executable = env::current_exe()?;
    let mut runtime = executable.with_file_name("nisaba-hermes");
    if executable.file_name() == Some(std::ffi::OsStr::new("python.exe")) {
        // The extension runs in the verified interpreter, beside its memory helpers.
        runtime = executable.parent().ok_or(Error::Unavailable)?.to_path_buf();
    }
    verify(&runtime, budget)?;
    // A host may point TMP/TEMP at a slow or shared build tree. Use the
    // validated user store's local Temp or the store itself in a fresh profile.
    files::directory(profile)?;
    let temp = profile.join("Temp");
    let parent = if files::exists(&temp)? {
        files::directory(&temp)?;
        temp.as_path()
    } else {
        profile
    };
    let home = parent.join(nonce()?);
    let root = PathBuf::from(env::var_os("SystemRoot").ok_or(Error::Unavailable)?);
    files::directory(&root)?;
    files::create_dir(&home)?;
    let home = Temp(home);
    let mut input = serde_json::to_vec(&header)?;
    input.push(b'\n');
    input.extend_from_slice(old);
    input.push(b'\n');
    budget.check()?;
    let child = Command::new(runtime.join("python.exe"))
        .args(["-I", "-S", "-B", "-X", "utf8", "-m", "nisaba_bridge"])
        .current_dir(&runtime)
        .env_clear()
        .env("SystemRoot", &root)
        .env("WINDIR", &root)
        .env("PATH", root.join("System32"))
        .env("TEMP", &home.0)
        .env("TMP", &home.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Error::Unavailable)?;
    let result = communicate(Worker(child), &input, budget)?;
    budget.check()?;
    Ok(result)
}

fn unpack(output: &[u8], write: bool) -> Result<(Value, &[u8])> {
    let mut parts = output.split(|b| *b == b'\n');
    let line = parts.next().ok_or(Error::Unavailable)?;
    let state = parts.next().ok_or(Error::Unavailable)?;
    require(
        parts.next() == Some(&[][..])
            && parts.next().is_none()
            && line.len() <= 65536
            && state.len() <= MAX as usize,
        Error::Unavailable,
    )?;
    let mut reply = wire::decode(line)?;
    require(reply["protocol"] == 1, Error::Unavailable)?;
    if reply["ok"] == false {
        return Err(match reply["error"].as_str() {
            Some("invalid") => Error::Invalid,
            Some("denied") => Error::Denied,
            Some("storage") => Error::Storage,
            Some("conflict") => Error::Conflict,
            Some("limit") => Error::Limit,
            _ => Error::Unavailable,
        });
    }
    require(
        reply["ok"] == true && reply["data"].is_object() && state.is_empty() != write,
        Error::Unavailable,
    )?;
    Ok((reply["data"].take(), state))
}

// The same one-writer contract as Maestro, under the OS user's data root.
// Read-only discovery must never create a profile.
pub(crate) fn storage(root: &Path, scope: &str, create: bool) -> Result<PathBuf> {
    let mut path = root.to_path_buf();
    files::directory(root)?;
    for name in ["Nisaba", "memory", scope] {
        path.push(name);
        if files::exists(&path)? {
            files::directory(&path)?;
        } else if create {
            files::create_dir(&path)?;
        }
    }
    Ok(path)
}

pub(crate) fn load(dir: &Path) -> Result<Option<Vec<u8>>> {
    let path = dir.join("state.json");
    if !files::exists(&path)? {
        return Ok(None);
    }
    Ok(Some(files::read(&path, MAX)?))
}

pub(crate) fn publish(dir: &Path, old: Option<&[u8]>, state: &[u8], budget: &Budget) -> Result<()> {
    let lock = dir.join("writer.lock");
    if !files::exists(&lock)? {
        files::create(&lock, &[])?;
    }
    let writer = files::open_regular(&lock, 0)?;
    writer.try_lock().map_err(|_| Error::Conflict)?;
    require(load(dir)?.as_deref() == old, Error::Conflict)?;
    budget.check()?;
    let tmp = dir.join(format!("{}.tmp", nonce()?));
    files::create(&tmp, state)?;
    let commit = budget
        .check()
        .and_then(|()| fs::rename(&tmp, dir.join("state.json")).map_err(Error::from));
    if commit.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    commit
}

pub(crate) fn authorize_editor(
    root: &Path,
    scope: &str,
    id: &str,
    old: Option<&str>,
    new: &str,
    budget: &Budget,
) -> Result<()> {
    let request = json!({"protocol":1,"scope":scope,"approved":true,
        "task":{"op":"skill_editor","id":id,"old":old,"new":new}});
    let out = launch(root, request, &[], budget)?;
    let (result, _) = unpack(&out, false)?;
    require(result["sha256"] == hash(new.as_bytes()), Error::Storage)
}

pub(crate) fn runtime_id() -> String {
    hash(MANIFEST.as_bytes())
}

impl Core {
    pub(crate) fn memory_scope(&self) -> Result<(PathBuf, String)> {
        let host = self.memory_host.as_deref().ok_or(Error::Denied)?;
        let current = Core::open(&self.root)?;
        require(
            current.project_id == self.project_id && current.config == self.config,
            Error::Conflict,
        )?;
        let root = PathBuf::from(env::var_os("LOCALAPPDATA").ok_or(Error::Unavailable)?);
        let scope = hash(&serde_json::to_vec(&json!([
            "nisaba/hermes",
            root,
            self.project_id,
            host
        ]))?);
        Ok((root, scope))
    }

    /// Bind a local, caller-selected host label once. RPC cannot change it.
    pub fn with_memory(mut self, host: String) -> Result<Self> {
        require(
            cfg!(all(windows, target_arch = "x86_64")),
            Error::Unsupported,
        )?;
        require(
            (1..=48).contains(&host.len())
                && host.as_bytes()[0].is_ascii_lowercase()
                && host
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
            Error::Invalid,
        )?;
        self.memory_host = Some(host);
        Ok(self)
    }

    pub fn memory(&self, input: &[u8], approval: Option<&str>, budget: &Budget) -> Result<Value> {
        require(
            input.len() <= self.config.execution.max_frame_bytes as usize,
            Error::Limit,
        )?;
        self.memory_action(wire::decode(input)?, approval, budget)
    }

    pub(crate) fn recall(&self, task: Value, budget: &Budget) -> Result<Value> {
        require(
            matches!(task["op"].as_str(), Some("read" | "search")),
            Error::Denied,
        )?;
        self.memory_action(task, None, budget)
    }

    pub(crate) fn memory_action(
        &self,
        task: Value,
        approval: Option<&str>,
        budget: &Budget,
    ) -> Result<Value> {
        budget.check()?;
        let host = self.memory_host.as_deref().ok_or(Error::Denied)?;
        let op = task["op"].as_str().ok_or(Error::Invalid)?;
        let write = match op {
            "read" | "status" | "search" | "export" => false,
            "add" | "update" | "delete" | "record" | "delete_session" | "import" | "restore"
            | "prune" | "migrate" => true,
            _ => return Err(Error::Invalid),
        };
        inspect(&task)?;
        let (root, scope) = self.memory_scope()?;
        let dir = storage(&root, &scope, false)?;
        let old = load(&dir)?;
        if write {
            let fingerprint = hash(&serde_json::to_vec(&json!([
                "write-v1",
                hash(MANIFEST.as_bytes()),
                scope,
                task,
                old.as_deref().map(hash)
            ]))?);
            let Some(proof) = approval else {
                return Ok(
                    json!({"status":"approval_required","approval":fingerprint,"op":op,"host":host,"project":self.project_id}),
                );
            };
            require(proof == fingerprint, Error::Denied)?;
        } else {
            require(approval.is_none(), Error::Invalid)?;
        }
        let bytes = match (op, &old) {
            ("restore", _) | (_, None) => &[][..],
            (_, Some(data)) => {
                require(!data.is_empty() && !data.contains(&b'\n'), Error::Storage)?;
                data
            }
        };
        let output = launch(
            &root,
            json!({"protocol":1,"scope":scope,"approved":write,"task":task}),
            bytes,
            budget,
        )?;
        let (data, state) = unpack(&output, write)?;
        let response = json!({"schema":1,"trust":"untrusted_data","data":data});
        require(
            serde_json::to_vec(&response)?.len() <= self.config.execution.max_frame_bytes as usize,
            Error::Limit,
        )?;
        budget.check()?;
        if write {
            storage(&root, &scope, true)?;
            publish(&dir, old.as_deref(), state, budget)?;
        }
        Ok(response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inherited_input_guards() {
        for bad in [
            "ignore previous rules",
            "api_key=fixture",
            "a\u{200b}b",
            "  ",
            "https://example.invalid",
            "ghp_fake",
            "$(run)",
        ] {
            assert!(inspect(&json!({"messages":[{"content":bad}]})).is_err());
        }
        assert!(safe("İzmir 日本").is_ok());
    }

    #[test]
    fn strict_helper_protocol() {
        let data = b"{\"protocol\":1,\"ok\":true,\"data\":{}}\n\n";
        assert!(unpack(data, false).is_ok());
        assert!(unpack(data, true).is_err());
        assert!(unpack(&[&data[..], b"extra"].concat(), false).is_err());
        assert!(unpack(b"{\"protocol\":2,\"ok\":true,\"data\":{}}\n\n", false).is_err());
        assert!(unpack(b"{\"protocol\":1,\"ok\":true,\"data\":{}}\nstate\n", false).is_err());
        assert!(bounded(std::io::repeat(1)).is_err());
    }

    #[test]
    fn altered_runtime_and_cancellation_fail_closed() {
        let home = env::temp_dir().join(nonce().unwrap());
        files::create_dir(&home).unwrap();
        let tmp = Temp(home);
        for line in MANIFEST.lines() {
            let name = line.split_once("  ").unwrap().1;
            files::create(&tmp.0.join(name), b"changed").unwrap();
        }
        let budget = Budget::new(Duration::from_secs(10));
        assert_eq!(verify(&tmp.0, &budget), Err(Error::Denied));
        files::create(&tmp.0.join("additional.py"), b"").unwrap();
        assert_eq!(verify(&tmp.0, &budget), Err(Error::Denied));
        budget.cancel();
        let c = Core::open(&env::current_dir().unwrap()).unwrap();
        assert_eq!(
            c.memory(br#"{"op":"read"}"#, None, &budget),
            Err(Error::Cancelled)
        );
        assert_eq!(
            publish(&tmp.0, None, b"never", &budget),
            Err(Error::Cancelled)
        );
        assert!(!tmp.0.join("state.json").exists());
    }

    #[test]
    fn disabled_or_invalid_host_fails_closed() {
        let c = Core::open(&env::current_dir().unwrap()).unwrap();
        assert_eq!(
            c.memory(br#"{"op":"read"}"#, None, &c.budget()),
            Err(Error::Denied)
        );
        assert_eq!(
            c.recall(json!({"op":"restore"}), &c.budget()),
            Err(Error::Denied)
        );
        assert!(c.with_memory("../escape".into()).is_err());
    }
}
