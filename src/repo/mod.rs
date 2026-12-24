//! Repository intelligence. Adapts NEE optimizer.rs, project_context.py and
//! compat/python/optimize.py at f1b786ca (Apache-2.0). One cache per Core.
mod discover;
mod git;
mod scan;

use crate::{Budget, Core, Error, Result, files, maestro::context::terms, require, review, wire};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Policy {
    #[default]
    Use,
    Off,
    Refresh,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Input {
    Clear {},
    Scan {
        query: String,
        #[serde(default)]
        revision: String,
        #[serde(default)]
        git: bool,
        #[serde(default)]
        cache: Policy,
        #[serde(default)]
        limit: Option<u8>,
    },
}

type Key = [u8; 32];
#[derive(Debug, Clone, Copy, Serialize)]
struct Signal {
    score: usize,
    line: Option<usize>,
    test: bool,
}

#[derive(Debug)]
struct Generation {
    at: Instant,
    rows: BTreeMap<Key, Signal>,
    seal: Key,
}
impl Generation {
    fn checksum(rows: &BTreeMap<Key, Signal>) -> Key {
        let mut h = Sha256::new();
        for (key, s) in rows {
            h.update(key);
            h.update(s.score.to_le_bytes());
            h.update(s.line.unwrap_or_default().to_le_bytes());
            h.update([s.test as u8]);
        }
        h.finalize().into()
    }
    fn valid(&self) -> bool {
        self.rows.len() <= 512
            && self.at.elapsed() < Duration::from_secs(300)
            && Self::checksum(&self.rows) == self.seal
    }
}

#[derive(Default, Debug)]
pub(crate) struct Repository {
    pub git: Option<PathBuf>,
    cache: Mutex<Option<Generation>>,
}

// Keep whole Rust identifiers alongside their component words. This also
// recognizes literal API names while weak language terms add no evidence.
pub(crate) fn rust_terms(text: &str) -> BTreeSet<String> {
    const COMMON: &[&str] = &[
        "an", "as", "at", "be", "by", "can", "crate", "do", "else", "enum", "false", "fn", "if",
        "impl", "in", "into", "is", "it", "let", "mod", "mut", "new", "not", "of", "on", "or",
        "pub", "rs", "rust", "self", "src", "struct", "super", "that", "this", "to", "true",
        "type", "use", "with",
    ];
    let mut keys = terms(text);
    for word in text.split(|c: char| !c.is_alphanumeric() && c != '_') {
        if word.contains('_') && word.len() > 2 {
            keys.insert(word.to_lowercase());
        }
        for part in word.split('_') {
            if part.chars().skip(1).any(char::is_uppercase) {
                let mut start = 0;
                for (i, _) in part
                    .char_indices()
                    .skip(1)
                    .filter(|(_, c)| c.is_uppercase())
                {
                    if i > start + 1 {
                        keys.insert(part[start..i].to_lowercase());
                    }
                    start = i;
                }
                if part.len() > start + 1 {
                    keys.insert(part[start..].to_lowercase());
                }
            }
        }
    }
    keys.retain(|s| !COMMON.contains(&s.as_str()));
    keys
}

fn rust_target(row: &str, compound: bool) -> Option<(&str, bool)> {
    let row = row.split("//").next().unwrap_or("").trim();
    let mut words = row
        .split_whitespace()
        .skip_while(|w| matches!(*w, "pub" | "pub(crate)" | "pub(super)" | "async" | "unsafe"));
    let kind = words.next()?;
    let declaration = matches!(
        kind,
        "fn" | "struct" | "enum" | "trait" | "type" | "const" | "static" | "union"
    );
    let name = if declaration {
        words
            .next()
            .unwrap_or("")
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .next()
            .unwrap_or("")
    } else if matches!(kind, "use" | "mod" | "impl")
        || row.contains("::")
        || row.contains('.') && row.contains('(')
        || compound && row.contains('_')
    {
        row
    } else {
        return None;
    };
    Some((name, declaration))
}

fn rust_rank(
    path: &str,
    code: &str,
    query: &BTreeSet<String>,
    budget: &Budget,
) -> Result<(usize, Option<usize>)> {
    // A matching ancestor alone is weak evidence for its descendants.
    let module = path.strip_suffix("/mod.rs").unwrap_or(path);
    let leaf = module.rsplit('/').next().unwrap_or(module);
    let path_score = rust_terms(path).intersection(query).count().min(2)
        + rust_terms(leaf).intersection(query).count().min(2);
    let compound = query.iter().any(|word| word.contains('_'));
    let mut best = 0;
    let mut line = None;
    for (i, row) in code.lines().enumerate() {
        budget.check()?;
        let Some((name, declaration)) = rust_target(row, compound) else {
            continue;
        };
        let keys = rust_terms(name);
        let mut hits = keys.intersection(query);
        let Some(first) = hits.next() else { continue };
        let exact = first.contains('_') || hits.clone().any(|w| w.contains('_'));
        // A single mention or import is weaker than a declaration. Repeated
        // uses never accumulate, so file size cannot outweigh a definition.
        let points = match (declaration, exact, hits.next().is_some()) {
            (true, true, _) => 6,
            (false, true, _) | (true, false, true) => 5,
            (true, false, false) => 2 + usize::from(path_score > 0),
            (false, false, true) => 2,
            (false, false, false) => 1,
        };
        if points > best {
            best = points;
            line = Some(i + 1);
        }
    }
    Ok((path_score + best, line))
}

fn rank(path: &str, code: &str, query: &BTreeSet<String>, budget: &Budget) -> Result<Signal> {
    let overlap = |name: &str| terms(name).intersection(query).count();
    let mut score = overlap(path);
    let mut best = 0;
    let mut line = None;
    let mut symbol = |name: &str, n: usize| {
        let points = overlap(name);
        if points > best {
            best = points;
            line = Some(n);
        }
    };
    let mut test = path.starts_with("tests/")
        || path.rsplit('/').next().is_some_and(|n| {
            n.starts_with("test_") || n.contains("_test.") || n.contains(".test.")
        });
    if path.ends_with(".rs") {
        let (score, line) = rust_rank(path, code, query, budget)?;
        return Ok(Signal { score, line, test });
    }
    if path.ends_with(".py") {
        let e = review::Evidence::analyze(path, code, budget)?;
        test |= e.tests > 0;
        for (name, n) in e.symbols {
            symbol(name, n);
        }
    } else {
        for (i, row) in code.lines().enumerate() {
            budget.check()?;
            let mut words = row.split_whitespace().skip_while(|w| {
                matches!(
                    *w,
                    "pub"
                        | "pub(crate)"
                        | "export"
                        | "async"
                        | "public"
                        | "static"
                        | "default"
                        | "unsafe"
                )
            });
            if let Some(
                "fn" | "function" | "struct" | "enum" | "class" | "interface" | "const" | "type"
                | "func" | "trait",
            ) = words.next()
                && let Some(token) = words.next()
            {
                symbol(
                    token
                        .split(|c: char| !c.is_alphanumeric() && c != '_')
                        .next()
                        .unwrap_or(""),
                    i + 1,
                );
            }
        }
    }
    score += 2 * best;
    Ok(Signal { score, line, test })
}

impl Core {
    /// The embedding host alone selects a workspace and optional trusted Git.
    pub fn with_repo(mut self, git: Option<PathBuf>) -> Result<Self> {
        if let Some(bin) = &git {
            require(
                bin.is_absolute()
                    && bin.is_file()
                    && bin
                        .file_name()
                        .is_some_and(|name| name == if cfg!(windows) { "git.exe" } else { "git" })
                    && !bin.starts_with(&self.root),
                Error::Denied,
            )?;
            let exe = bin.canonicalize()?;
            require(!exe.starts_with(self.root.canonicalize()?), Error::Denied)?;
        }
        self.repo = Some(Repository {
            git,
            ..Default::default()
        });
        Ok(self)
    }

    pub fn repository(&self, input: &[u8], budget: &Budget) -> Result<Value> {
        require(
            input.len() <= self.config.execution.max_frame_bytes as usize,
            Error::Limit,
        )?;
        self.repo_request(wire::decode(input)?, budget)
    }

    pub(crate) fn repo_request(&self, value: Value, budget: &Budget) -> Result<Value> {
        self.ranked_request(value, budget, false)
    }

    fn ranked_request(
        &self,
        value: Value,
        budget: &Budget,
        local_locations: bool,
    ) -> Result<Value> {
        budget.check()?;
        let repo = self.repo.as_ref().ok_or(Error::Denied)?;
        require(value.is_object(), Error::Invalid)?;
        let mut state = repo.cache.try_lock().map_err(|_| Error::Conflict)?;
        let Input::Scan {
            query,
            revision,
            git,
            cache,
            limit,
        } = serde_json::from_value(value)?
        else {
            *state = None;
            return Ok(json!({"cleared":true}));
        };
        let cap = self.config.execution.max_files;
        let limit = limit.unwrap_or(cap);
        require(
            (1..=cap).contains(&limit)
                && query.len() <= 512
                && !query.trim().is_empty()
                && revision.len() <= 128,
            Error::Invalid,
        )?;
        let bin = if git {
            Some(repo.git.as_deref().ok_or(Error::Denied)?)
        } else {
            None
        };
        let current = Self::open(&self.root)?;
        require(
            current.project_id == self.project_id && current.config == self.config,
            Error::Conflict,
        )?;
        let mut snap = scan::Snapshot::default();
        snap.walk(&self.root, "", 0, budget)?;
        let changes = if let Some(bin) = bin {
            git::inspect(bin, &self.root, &snap, budget)?
        } else {
            BTreeMap::new()
        };
        let words = terms(&query);
        let rust_words = rust_terms(&query);
        let mut ns = Sha256::new();
        ns.update(serde_json::to_vec(&(
            "repo-v1",
            crate::VERSION,
            &self.project_id,
            &query,
            &revision,
            git,
            limit,
        ))?);
        ns.update(snap.ignore.finalize());
        if state.as_ref().is_some_and(|g| !g.valid()) {
            *state = None;
        }
        let mut rows = BTreeMap::new();
        let mut ranked = Vec::new();
        let mut hits = 0;
        for (path, bytes) in &snap.sources {
            budget.check()?;
            let key: Key = ns
                .clone()
                .chain_update(path.as_bytes())
                .chain_update([0])
                .chain_update(bytes)
                .finalize()
                .into();
            let signal = if cache == Policy::Use
                && let Some(s) = state.as_ref().and_then(|g| g.rows.get(&key))
            {
                hits += 1;
                *s
            } else {
                let code = std::str::from_utf8(bytes).map_err(|_| Error::Invalid)?;
                if review::sensitive_source(path, code) {
                    continue;
                }
                rank(
                    path,
                    code,
                    if path.ends_with(".rs") {
                        &rust_words
                    } else {
                        &words
                    },
                    budget,
                )?
            };
            if cache != Policy::Off {
                rows.insert(key, signal);
            }
            ranked.push((path, signal, changes.contains_key(path)));
        }
        ranked.sort_unstable_by_key(|&(path, s, changed)| {
            (Reverse(s.score), Reverse(changed), s.test, path)
        });
        let count = ranked.len();
        let locations = if local_locations {
            Some(discover::locations(
                &ranked,
                &snap.sources,
                limit.into(),
                &rust_words,
            )?)
        } else {
            None
        };
        let top=ranked.into_iter().take(limit.into()).map(|(path,signal,changed)|
            json!({"path":path,"context":signal,"changed":git.then_some(changed)})).collect::<Vec<_>>();
        let diff = changes.values().take(limit.into()).collect::<Vec<_>>();
        let mut output = json!({"schema":1,"indexed":count,"entries":snap.entries,"files":top,
            "coverage_warning":(snap.source_entries > count)
                .then_some("Some source entries were excluded from the index. Review coverage is incomplete."),
            "git":git.then(||json!({"changed":changes.len(),"files":diff})),
            "cache":{"hits":hits,"misses":count-hits,"policy":cache}});
        if let Some(locations) = locations {
            output["locations"] = json!(locations);
        }
        require(
            serde_json::to_vec(&output)?.len() <= self.config.execution.max_frame_bytes as usize,
            Error::Limit,
        )?;
        budget.check()?;
        if cache != Policy::Off {
            // Atomic generation swap. Deletions drop old keys. No paths, text or prompts retained.
            *state = Some(Generation {
                at: if hits == 0 {
                    Instant::now()
                } else {
                    state.as_ref().ok_or(Error::Conflict)?.at
                },
                seal: Generation::checksum(&rows),
                rows,
            });
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expired_or_corrupt_generations_are_cache_misses() {
        let rows = BTreeMap::from([(
            [0u8; 32],
            Signal {
                score: 3,
                line: Some(1),
                test: false,
            },
        )]);
        let mut gen1 = Generation {
            at: Instant::now(),
            seal: Generation::checksum(&rows),
            rows,
        };
        assert!(gen1.valid());
        gen1.seal[0] ^= 1;
        assert!(!gen1.valid());
        gen1.seal = Generation::checksum(&gen1.rows);
        gen1.at -= Duration::from_secs(301);
        assert!(!gen1.valid());
    }
}
