//! Optional host-pinned Git. Only read tree/index records and object IDs.
//! No worktree commands, diff drivers, filters, hooks, shell or network.
use super::*;
use std::{
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

const LIMIT: usize = 8 * 1024 * 1024;
fn run(bin: &Path, root: &Path, args: &[&str], input: Vec<u8>, budget: &Budget) -> Result<Vec<u8>> {
    budget.check()?;
    let mut cmd = Command::new(bin);
    cmd.current_dir(root).env_clear();
    #[cfg(windows)]
    if let Some(win) = std::env::var_os("SystemRoot") {
        cmd.env("SystemRoot", win);
    }
    let mut child = cmd
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_ALLOW_PROTOCOL", "")
        .args([
            "--no-pager",
            "--git-dir=.git",
            "--work-tree=.",
            "-c",
            "core.fsmonitor=false",
            "-c",
            if cfg!(windows) {
                "core.hooksPath=NUL"
            } else {
                "core.hooksPath=/dev/null"
            },
            "-c",
            "protocol.allow=never",
            "-c",
            "maintenance.auto=false",
            "-c",
            "gc.auto=0",
        ])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdin = child.stdin.take().ok_or(Error::Storage)?;
    let stdout = child.stdout.take().ok_or(Error::Storage)?;
    thread::scope(|scope| {
        let writer = scope.spawn(move || stdin.write_all(&input));
        let reader = scope.spawn(move || {
            let mut data = Vec::new();
            stdout.take(LIMIT as u64 + 1).read_to_end(&mut data)?;
            require(data.len() <= LIMIT, Error::Limit)?;
            Ok::<_, Error>(data)
        });
        let status = loop {
            if let Err(e) = budget.check() {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
            if let Some(s) = child.try_wait()? {
                break s;
            }
            thread::sleep(Duration::from_millis(2));
        };
        let data = reader.join().map_err(|_| Error::Storage)??;
        require(status.success(), Error::Unavailable)?;
        writer.join().map_err(|_| Error::Storage)??;
        Ok(data)
    })
}

type Tree = BTreeMap<String, String>;
fn tree(bytes: &[u8], index: bool) -> Result<Tree> {
    let mut tree = Tree::new();
    for line in bytes.split(|b| *b == 0).filter(|s| !s.is_empty()) {
        let (meta, path) = std::str::from_utf8(line)
            .map_err(|_| Error::Unsupported)?
            .split_once('\t')
            .ok_or(Error::Invalid)?;
        let mut parts = meta.split(' ');
        let mode = parts.next();
        let a = parts.next().ok_or(Error::Invalid)?;
        let b = parts.next().ok_or(Error::Invalid)?;
        require(!index || b == "0", Error::Conflict)?;
        if !matches!(mode, Some("100644" | "100755")) {
            continue;
        }
        let id = if index { a } else { b };
        require(
            matches!(id.len(), 40 | 64) && id.bytes().all(|x| x.is_ascii_hexdigit()),
            Error::Invalid,
        )?;
        require(tree.len() < 4096, Error::Limit)?;
        tree.insert(path.to_owned(), id.to_owned());
    }
    Ok(tree)
}

fn blobs<'a>(ids: &BTreeSet<&str>, mut bytes: &'a [u8]) -> Result<BTreeMap<String, &'a [u8]>> {
    let mut map = BTreeMap::new();
    for key in ids {
        let n = bytes
            .iter()
            .position(|b| *b == b'\n')
            .ok_or(Error::Invalid)?;
        let head = std::str::from_utf8(&bytes[..n]).map_err(|_| Error::Invalid)?;
        let len = head
            .strip_prefix(&format!("{key} blob "))
            .and_then(|s| s.parse::<usize>().ok())
            .ok_or(Error::Invalid)?;
        bytes = &bytes[n + 1..];
        require(bytes.get(len) == Some(&b'\n'), Error::Invalid)?;
        map.insert(key.to_string(), &bytes[..len]);
        bytes = &bytes[len + 1..];
    }
    require(bytes.is_empty(), Error::Invalid)?;
    Ok(map)
}

// Single replacement span per transition. No raw lines or prompts leave the core.
fn change(old: Option<&str>, new: Option<&str>) -> Option<Value> {
    if old == new {
        return None;
    }
    let lines = |s: &str| {
        s.split_inclusive('\n')
            .map(|line| line.replace("\r\n", "\n"))
            .collect::<Vec<_>>()
    };
    let left = lines(old.unwrap_or_default());
    let right = lines(new.unwrap_or_default());
    if left == right && old.is_some() == new.is_some() {
        return None;
    }
    let start = left.iter().zip(&right).take_while(|(a, b)| a == b).count();
    let tail = left[start..]
        .iter()
        .rev()
        .zip(right[start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let status = if old.is_none() {
        "added"
    } else if new.is_none() {
        "deleted"
    } else {
        "modified"
    };
    Some(
        json!({"status":status,"line":start+1,"before":left.len()-start-tail,"after":right.len()-start-tail}),
    )
}

// Check the local Git metadata boundary before invoking the trusted binary.
// Never recurse into worktree links or follow object alternates.
fn validate(dir: &Path, depth: usize, left: &mut usize, budget: &Budget) -> Result<()> {
    require(depth <= 12, Error::Limit)?;
    for entry in std::fs::read_dir(dir)? {
        budget.check()?;
        *left = left.checked_sub(1).ok_or(Error::Limit)?;
        let entry = entry?;
        let meta = entry.metadata()?;
        files::plain(&meta)?;
        if meta.is_dir() {
            validate(&entry.path(), depth + 1, left, budget)?;
        } else {
            require(meta.is_file(), Error::Denied)?;
        }
    }
    Ok(())
}

pub(super) fn inspect(
    bin: &Path,
    root: &Path,
    snap: &scan::Snapshot,
    budget: &Budget,
) -> Result<BTreeMap<String, Value>> {
    let dir = root.join(".git");
    files::directory(&dir)?;
    let mut left = 16384;
    validate(&dir, 0, &mut left, budget)?;
    // Local includes can refer to configuration outside the host grant.
    let cfg = files::read(&dir.join("config"), 65536)?;
    let cfg = std::str::from_utf8(&cfg).map_err(|_| Error::Denied)?;
    require(
        !cfg.lines().any(|line| {
            let l = line.trim().to_ascii_lowercase();
            l.starts_with('[')
                && l.trim_start_matches('[')
                    .trim_start()
                    .starts_with("include")
                || l.ends_with('\\')
        }),
        Error::Denied,
    )?;
    for sub in ["objects", "refs"] {
        files::directory(&dir.join(sub))?;
    }
    for path in [
        "index",
        "HEAD",
        "config",
        "packed-refs",
        "objects/info",
        "objects/pack",
        "refs/heads",
    ] {
        let file = dir.join(path);
        if files::exists(&file)? {
            files::plain(&file.symlink_metadata()?)?;
        }
    }
    for path in [
        "commondir",
        "objects/info/alternates",
        "objects/info/http-alternates",
    ] {
        require(!files::exists(&dir.join(path))?, Error::Denied)?;
    }
    let read = |args: &[&str]| run(bin, root, args, vec![], budget);
    let index = tree(&read(&["ls-files", "--stage", "-z"])?, true)?;
    let head = tree(&read(&["ls-tree", "-r", "-z", "HEAD"])?, false)?;
    let paths = index
        .keys()
        .chain(head.keys())
        .chain(snap.sources.keys())
        .filter(|p| snap.sources.contains_key(*p) || snap.deleted_allowed(p))
        .collect::<BTreeSet<_>>();
    require(paths.len() <= 512, Error::Limit)?;
    let ids = paths
        .iter()
        .flat_map(|p| [index.get(*p), head.get(*p)])
        .flatten()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    let input = ids.iter().flat_map(|s| s.bytes().chain([b'\n'])).collect();
    let raw = run(bin, root, &["cat-file", "--batch"], input, budget)?;
    let blobs = blobs(&ids, &raw)?;
    let mut out = BTreeMap::new();
    for path in paths {
        budget.check()?;
        let mut contents = [None; 3];
        let versions = [
            head.get(path).map(|id| blobs[id]),
            index.get(path).map(|id| blobs[id]),
            snap.sources.get(path).map(Vec::as_slice),
        ];
        let mut skip = false;
        for (slot, bytes) in contents.iter_mut().zip(versions) {
            if let Some(data) = bytes {
                let Ok(s) = std::str::from_utf8(data) else {
                    skip = true;
                    break;
                };
                if s.len() > 256 * 1024 || s.contains('\0') || review::sensitive(s) {
                    skip = true;
                    break;
                }
                *slot = Some(s);
            }
        }
        if skip {
            continue;
        }
        let [a, b, c] = contents;
        let staged = change(a, b);
        let work = change(b, c);
        if staged.is_some() || work.is_some() {
            out.insert(path.clone(),json!({"path":path,"staged":staged,"worktree":work,"untracked":a.is_none()&&b.is_none()}));
        }
    }
    Ok(out)
}
