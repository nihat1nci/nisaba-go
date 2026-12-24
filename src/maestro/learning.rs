//! Local skill registry. Adapted from NEE f1b786ca (Apache-2.0) skills.py,
//! optimizer.rs and memory/learning/{state,types,mod}.rs. No trainer or scripts.
use super::*;
use crate::{
    hermes,
    review::{Review, Row},
    wire,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

const TTL: u64 = 30 * 86400 * 1000;
const RECEIPTS: usize = 128;
const INDEX: usize = 32;
const FORMAT: &str = "nisaba-local-review-v1";
const GRANT: &str = "read:index";

#[derive(Debug, Copy, Clone, Serialize, Deserialize, PartialEq, Eq, Ord, PartialOrd)]
#[serde(rename_all = "kebab-case")]
pub enum SkillId {
    TestsFirst,
    SyntaxFirst,
}

impl SkillId {
    fn name(self) -> &'static str {
        match self {
            Self::TestsFirst => "tests-first",
            Self::SyntaxFirst => "syntax-first",
        }
    }
    fn phrases(self) -> &'static [&'static str] {
        match self {
            Self::TestsFirst => &[
                "test",
                "tests",
                "regression",
                "unit tests",
                "test tanımları",
            ],
            Self::SyntaxFirst => &["syntax", "syntax error", "sözdizimi", "söz dizimi"],
        }
    }
    fn found(self, row: &Row) -> bool {
        match self {
            Self::TestsFirst => row.test_definitions > 0,
            Self::SyntaxFirst => row.syntax_error_line.is_some(),
        }
    }
    fn description(self) -> &'static str {
        match self {
            Self::TestsFirst => "Prioritize test definitions for test queries.",
            Self::SyntaxFirst => "Prioritize incomplete assignments for syntax checks.",
        }
    }
    fn document(self, trigger: &str) -> String {
        let name = self.name();
        let description = self.description();
        format!(
            "---\nname: {name}\ndescription: {description}\n---\n\n# {name}\n\nFor the exact phrase \"{trigger}\", {description}\nKeep every index entry and warning. Read only the supplied index.\n"
        )
    }
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Capture {
        session: String,
        task: Task,
        review: Review,
        id: SkillId,
        trigger: String,
        consent: String,
    },
    Propose {
        id: SkillId,
        revision: String,
        trigger: String,
        markdown: Option<String>,
    },
    List {},
    Prune {},
    Inspect {
        id: SkillId,
        version: u32,
    },
    Approve {
        id: SkillId,
        version: u32,
    },
    Reject {
        id: SkillId,
        version: u32,
    },
    Disable {
        id: SkillId,
        version: u32,
    },
    Rollback {
        id: SkillId,
        version: u32,
    },
    Forget {
        id: SkillId,
        revision: String,
    },
    Review {
        task: Task,
        review: Review,
        #[serde(default)]
        no_skills: bool,
    },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    id: SkillId,
    trigger: String,
    revision: String,
    // Only one-way local identifiers and counters leave the transient review.
    task: String,
    session: String,
    area: String,
    source: String,
    report: String,
    success: bool,
    before: u32,
    after: u32,
    at: u64,
}
impl Receipt {
    fn current(&self, now: u64) -> bool {
        self.at <= now && now - self.at < TTL
    }
    fn useful(&self) -> bool {
        self.success && self.after == 1 && self.before > self.after
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Copy, Clone)]
#[serde(rename_all = "snake_case")]
enum Status {
    Candidate,
    Active,
    Rejected,
    Disabled,
    Superseded,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
#[serde(deny_unknown_fields)]
struct Manifest {
    id: SkillId,
    version: u32,
    revision: String,
    trigger: String,
    description: String,
    tags: Vec<String>,
    source: String,
    compatibility: String,
    permission: String,
    scope: String,
    checksum: String,
    evaluations: Vec<String>,
    expires: u64,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    manifest: Manifest,
    binding: String,
    status: Status,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Registry {
    sequence: u32,
    outcomes: Vec<Receipt>,
    entries: Vec<Entry>,
    withdrawn: BTreeMap<String, u64>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    schema: u8,
    scope: String,
    state: Registry,
    checksum: String,
}

fn label(s: &str) -> Result<()> {
    hermes::safe(s)?;
    require(
        !crate::review::sensitive(s)
            && s.len() <= 64
            && s.as_bytes()[0].is_ascii_alphanumeric()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b)),
        Error::Denied,
    )
}

fn price(plan: &Plan, bytes: usize) -> Result<Usage> {
    let mut cost = Usage::default();
    cost.reserve(&plan.limits, 1, bytes.try_into().map_err(|_| Error::Limit)?)?;
    Ok(cost)
}

pub(super) fn require_inspect(task: &Task) -> Result<()> {
    label(&task.revision)?;
    require(task.intent == Intent::Inspect, Error::Denied)
}

fn read_plan(core: &Core, task: &Task) -> Result<Plan> {
    require_inspect(task)?;
    let p = plan(core, task, &Profile::offline())?;
    require(
        p.steps.len() == 1
            && p.steps[0].supported
            && p.steps[0].node.scope == Scope::Read
            && p.steps[0].node.role == Role::Executor
            && !p.steps[0].requires_approval,
        Error::Denied,
    )?;
    Ok(p)
}

fn inspect(
    core: &Core,
    task: &Task,
    review: &Review,
    budget: &Budget,
) -> Result<(Plan, crate::Report)> {
    let p = read_plan(core, task)?;
    require(
        task.paths.iter().collect::<BTreeSet<_>>() == review.files.keys().collect(),
        Error::Conflict,
    )?;
    let b = budget.capped(Duration::from_millis(task.limits.millis.into()));
    hermes::safe(&review.objective)?;
    let result = review.run(core.config.execution.max_files, &b)?;
    price(&p, result.input_bytes)?;
    b.check()?;
    Ok((p, result))
}

fn measure(id: SkillId, ranked: &[Row]) -> (u32, u32, bool) {
    // Measure real positions in the mock host's sequential inspection order.
    let before = ranked.iter().position(|r| id.found(r));
    let mut ordered = ranked.iter().collect::<Vec<_>>();
    ordered.sort_by_key(|r| !id.found(r));
    let after = ordered.iter().position(|r| id.found(r));
    let count = |n: Option<usize>| n.map_or(ranked.len(), |i| i + 1) as u32;
    (count(before), count(after), before.is_some())
}

impl Registry {
    fn decode(bytes: Option<&[u8]>, scope: &str, now: u64) -> Result<Self> {
        let Some(bytes) = bytes else {
            return Ok(Self::default());
        };
        require(bytes.len() <= 262144, Error::Limit)?;
        let saved: Saved = serde_json::from_value(wire::decode(bytes)?)?;
        require(saved.schema == 1 && saved.scope == scope, Error::Denied)?;
        let state = saved.state;
        require(saved.checksum == digest(&(scope, &state))?, Error::Storage)?;
        state.validate(scope, now)?;
        Ok(state)
    }
    fn seal(&self, scope: &str, now: u64) -> Result<Vec<u8>> {
        self.validate(scope, now)?;
        let bytes = serde_json::to_vec(&json!({"schema":1,"scope":scope,"state":self,
            "checksum":digest(&(scope,self))?}))?;
        require(bytes.len() <= 262144, Error::Limit)?;
        Ok(bytes)
    }

    fn validate(&self, scope: &str, now: u64) -> Result<()> {
        require(
            self.entries.len() <= INDEX
                && self.outcomes.len() <= RECEIPTS
                && self.withdrawn.len() <= RECEIPTS,
            Error::Limit,
        )?;
        let mut keys = BTreeSet::new();
        let mut tasks = BTreeSet::new();
        let mut sources = BTreeSet::new();
        let mut live = BTreeSet::new();
        for r in &self.outcomes {
            label(&r.revision)?;
            require(
                r.id.phrases().contains(&r.trigger.as_str())
                    && r.at <= now
                    && tasks.insert(&r.task)
                    && sources.insert(&r.source)
                    && r.before >= r.after
                    && r.after >= 1
                    && r.before <= 64
                    && [&r.task, &r.session, &r.report, &r.area, &r.source]
                        .iter()
                        .all(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())),
                Error::Storage,
            )?;
        }
        for e in &self.entries {
            let m = &e.manifest;
            label(&m.revision)?;
            require(
                m.scope == scope
                    && m.permission == GRANT
                    && m.compatibility == FORMAT
                    && m.description == m.id.description()
                    && m.tags == [m.trigger.as_str()]
                    && m.id.phrases().contains(&m.trigger.as_str())
                    && matches!(m.source.as_str(), "local-review" | "untrusted-import")
                    && keys.insert(m.version)
                    && m.version > 0
                    && m.version <= self.sequence
                    && m.evaluations.len() >= 2
                    && e.binding == digest(m)?,
                Error::Storage,
            )?;
            if e.status == Status::Active {
                require(live.insert((m.id, &m.revision)), Error::Conflict)?;
            }
        }
        Ok(())
    }

    fn prune(&mut self, now: u64) -> Value {
        let entries = self.entries.len();
        let outcomes = self.outcomes.len();
        self.entries.retain(|e| e.manifest.expires > now);
        self.outcomes.retain(|r| r.current(now));
        self.withdrawn.retain(|_, expiry| *expiry > now);
        json!({"removed_versions":entries-self.entries.len(),"removed_outcomes":outcomes-self.outcomes.len()})
    }

    fn record(&mut self, r: Receipt, now: u64) -> Result<Value> {
        self.withdrawn.retain(|_, expiry| *expiry > now);
        require(!self.withdrawn.contains_key(&r.source), Error::Denied)?;
        require(
            !self
                .outcomes
                .iter()
                .any(|x| x.task == r.task || x.source == r.source),
            Error::Conflict,
        )?;
        let summary = json!({"receipt":r.report,"success":r.success,"before":r.before,"after":r.after,
            "id":r.id,"revision":r.revision,"trigger":r.trigger});
        self.outcomes.push(r);
        Ok(summary)
    }

    fn evidence(
        &self,
        id: SkillId,
        trigger: &str,
        revision: &str,
        now: u64,
    ) -> Result<(Vec<String>, u64)> {
        let rows: Vec<_> = self
            .outcomes
            .iter()
            .filter(|r| {
                r.id == id && r.trigger == trigger && r.revision == revision && r.current(now)
            })
            .collect();
        let sessions = rows.iter().map(|r| &r.session).collect::<BTreeSet<_>>();
        require(
            sessions.len() >= 2
                && signals::consensus(rows.iter().map(|r| (&r.area, r.useful()))) == Some(true),
            Error::Denied,
        )?;
        let expiry = rows.iter().map(|r| r.at + TTL).min().ok_or(Error::Denied)?;
        Ok((rows.iter().map(|r| r.report.clone()).collect(), expiry))
    }

    fn eligible(&self, m: &Manifest, now: u64) -> bool {
        m.expires > now
            && self
                .evidence(m.id, &m.trigger, &m.revision, now)
                .is_ok_and(|(ids, expiry)| {
                    expiry == m.expires && m.evaluations.iter().all(|ev| ids.contains(ev))
                })
    }

    fn active(&self, id: SkillId, revision: &str) -> Option<&Manifest> {
        self.entries
            .iter()
            .find(|e| {
                e.status == Status::Active && e.manifest.id == id && e.manifest.revision == revision
            })
            .map(|e| &e.manifest)
    }

    fn propose(
        &mut self,
        scope: &str,
        id: SkillId,
        revision: String,
        trigger: String,
        markdown: Option<String>,
        now: u64,
    ) -> Result<Value> {
        label(&revision)?;
        require(id.phrases().contains(&trigger.as_str()), Error::Invalid)?;
        let (evaluations, expires) = self.evidence(id, &trigger, &revision, now)?;
        let document = id.document(&trigger);
        // Untrusted imports must match the complete declarative template byte for byte.
        // No paths, executable assets, frontmatter grants or arbitrary body interpolation.
        if let Some(md) = &markdown {
            require(md == &document, Error::Denied)?;
        }
        let checksum = hash(document.as_bytes());
        require(
            !self.entries.iter().any(|e| {
                e.manifest.id == id
                    && e.manifest.revision == revision
                    && (e.status == Status::Candidate
                        || e.manifest.checksum == checksum && e.manifest.expires > now)
            }),
            Error::Conflict,
        )?;
        self.sequence = self.sequence.checked_add(1).ok_or(Error::Limit)?;
        let m = Manifest {
            id,
            version: self.sequence,
            revision,
            trigger: trigger.clone(),
            tags: vec![trigger],
            description: id.description().to_owned(),
            source: if markdown.is_some() {
                "untrusted-import"
            } else {
                "local-review"
            }
            .to_owned(),
            permission: GRANT.to_owned(),
            compatibility: FORMAT.to_owned(),
            scope: scope.to_owned(),
            checksum,
            evaluations,
            expires,
        };
        self.entries.push(Entry {
            binding: digest(&m)?,
            manifest: m,
            status: Status::Candidate,
        });
        self.inspect_version(id, self.sequence, now)
    }

    fn index(&self, id: SkillId, version: u32) -> Result<usize> {
        self.entries
            .iter()
            .position(|e| e.manifest.id == id && e.manifest.version == version)
            .ok_or(Error::Conflict)
    }

    fn inspect_version(&self, id: SkillId, version: u32, now: u64) -> Result<Value> {
        let e = &self.entries[self.index(id, version)?];
        let m = &e.manifest;
        let prior = self
            .active(id, &m.revision)
            .map(Manifest::load)
            .transpose()?;
        let history = self
            .outcomes
            .iter()
            .filter(|r| r.id == id && r.trigger == m.trigger && r.revision == m.revision)
            .map(|r| {
                json!({"receipt":r.report,"at":r.at,"before":r.before,"after":r.after,
                "success":r.success,"current":r.current(now)})
            })
            .collect::<Vec<_>>();
        Ok(json!({"status":e.status,"manifest":m,"history":history,
            "eligible":!matches!(e.status,Status::Rejected|Status::Disabled)&&self.eligible(m,now),
            "diff":{"before":prior,"after":m.load()?},
            "memory_proposal":{"op":"add","kind":"skill","session":format!("review-{version}"),
            "revision":m.revision,"text":format!("Suggested local index procedure {} v{} for {}.",id.name(),version,m.trigger)}}))
    }

    fn decide(
        &mut self,
        id: SkillId,
        version: u32,
        next: Status,
        rollback: bool,
        now: u64,
    ) -> Result<Value> {
        let at = self.index(id, version)?;
        let entry = &self.entries[at];
        let valid = matches!(
            (entry.status, next, rollback),
            (Status::Candidate, Status::Active | Status::Rejected, false)
                | (Status::Active, Status::Disabled, false)
                | (Status::Superseded, Status::Active, true)
        );
        require(valid, Error::Conflict)?;
        if next == Status::Active {
            require(self.eligible(&entry.manifest, now), Error::Denied)?;
            let rev = entry.manifest.revision.clone();
            for previous in &mut self.entries {
                if previous.status == Status::Active
                    && previous.manifest.id == id
                    && previous.manifest.revision == rev
                {
                    previous.status = Status::Superseded;
                }
            }
        }
        self.entries[at].status = next;
        Ok(json!({"id":id,"version":version,"status":next}))
    }

    fn forget(&mut self, id: SkillId, revision: &str, now: u64) -> Result<Value> {
        label(revision)?;
        self.withdrawn.retain(|_, expiry| *expiry > now);
        let mut removed = 0;
        self.outcomes.retain(|r| {
            if r.id != id || r.revision != revision {
                return true;
            }
            if r.current(now) {
                self.withdrawn.insert(r.source.clone(), r.at + TTL);
            }
            removed += 1;
            false
        });
        self.entries
            .retain(|e| e.manifest.id != id || e.manifest.revision != revision);
        Ok(json!({"removed":removed,"id":id,"revision":revision}))
    }

    fn select(
        &self,
        grants: &[SkillId],
        objective: &str,
        revision: &str,
        now: u64,
    ) -> Result<Option<&Manifest>> {
        if grants.is_empty() {
            return Ok(None);
        }
        let mut scores = vec![];
        for entry in &self.entries {
            let m = &entry.manifest;
            if entry.status != Status::Active
                || m.revision != revision
                || !grants.contains(&m.id)
                || !self.eligible(m, now)
                || !signals::matches(objective, &m.trigger)?
            {
                continue;
            }
            scores.push((
                (
                    m.trigger.split_whitespace().count(),
                    m.evaluations.len().min(20),
                ),
                m,
            ));
        }
        scores.sort_by_key(|(score, _)| *score);
        if scores.len() > 1 && scores[scores.len() - 2].0 == scores[scores.len() - 1].0 {
            return Ok(None);
        }
        Ok(scores.last().map(|(_, m)| *m))
    }
}

impl Manifest {
    fn load(&self) -> Result<String> {
        let body = self.id.document(&self.trigger);
        require(hash(body.as_bytes()) == self.checksum, Error::Storage)?;
        Ok(body)
    }
}

impl Core {
    /// Host process grants are never taken from RPC request data.
    pub fn with_skill(mut self, grant: &str) -> Result<Self> {
        let id: SkillId = serde_json::from_value(json!(grant))?;
        require(
            self.memory_host.is_some() && !self.skill_grants.contains(&id),
            Error::Denied,
        )?;
        self.skill_grants.push(id);
        Ok(self)
    }

    pub fn skills(&self, input: &[u8], approval: Option<&str>, budget: &Budget) -> Result<Value> {
        require(
            input.len() <= self.config.execution.max_frame_bytes as usize,
            Error::Limit,
        )?;
        self.skill_action(wire::decode(input)?, approval, budget)
    }

    pub(crate) fn skill_review(&self, request: Value, budget: &Budget) -> Result<Value> {
        require(
            !self.skill_grants.is_empty() && request["op"] == "review",
            Error::Denied,
        )?;
        self.skill_action(request, None, budget)
    }

    fn skill_storage(&self) -> Result<(std::path::PathBuf, String, std::path::PathBuf)> {
        let (root, parent) = self.memory_scope()?;
        let scope = digest(&(FORMAT, &parent))?;
        let dir = hermes::storage(&root, &scope, false)?;
        Ok((root, scope, dir))
    }

    pub(super) fn context_skill(
        &self,
        objective: &str,
        revision: &str,
    ) -> Result<Option<(SkillId, u32)>> {
        if self.skill_grants.is_empty() {
            return Ok(None);
        }
        let (_, scope, dir) = self.skill_storage()?;
        let now = now_ms()?;
        let registry = Registry::decode(hermes::load(&dir)?.as_deref(), &scope, now)?;
        registry
            .select(&self.skill_grants, objective, revision, now)?
            .map(|m| m.load().map(|_| (m.id, m.version)))
            .transpose()
    }

    fn skill_action(
        &self,
        request: Value,
        approval: Option<&str>,
        budget: &Budget,
    ) -> Result<Value> {
        budget.check()?;
        let (root, scope, dir) = self.skill_storage()?;
        let old = hermes::load(&dir)?;
        let now = now_ms()?;
        let mut registry = Registry::decode(old.as_deref(), &scope, now)?;
        let action: Action = serde_json::from_value(request.clone())?;
        let write = !matches!(
            action,
            Action::Inspect { .. } | Action::List {} | Action::Review { .. }
        );
        let challenge = digest(&(
            "skill-review-v1",
            hermes::runtime_id(),
            &scope,
            &request,
            old.as_deref().map(hash),
        ))?;
        if let Some(proof) = approval {
            require(write && proof == challenge, Error::Denied)?;
        }
        let mut edit = None;
        let data = match action {
            Action::Capture {
                session,
                task,
                review,
                id,
                trigger,
                consent,
            } => {
                require(consent == "local_only", Error::Denied)?;
                label(&session)?;
                require(
                    id.phrases().contains(&trigger.as_str())
                        && signals::matches(&review.objective, &trigger)?,
                    Error::Denied,
                )?;
                let (_, actual) = inspect(self, &task, &review, budget)?;
                let (before, after, success) = measure(id, &actual.ranked);
                let source = digest(&(&scope, &review.files))?;
                let report = digest(&(&scope, &source, &actual, id, &trigger))?;
                registry.record(
                    Receipt {
                        task: digest(&(&scope, task.id))?,
                        session: digest(&(&scope, session))?,
                        area: digest(&(&scope, review.files.keys().collect::<Vec<_>>()))?,
                        source,
                        report,
                        id,
                        trigger,
                        revision: task.revision,
                        success,
                        before,
                        after,
                        at: now,
                    },
                    now,
                )?
            }
            Action::Propose {
                id,
                revision,
                trigger,
                markdown,
            } => registry.propose(&scope, id, revision, trigger, markdown, now)?,
            Action::Inspect { id, version } => registry.inspect_version(id, version, now)?,
            Action::Prune {} => registry.prune(now),
            Action::List {} => {
                json!({"skills":registry.entries.iter().map(|e|json!({"manifest":e.manifest,
                "status":e.status,"eligible":!matches!(e.status,Status::Rejected|Status::Disabled)&&registry.eligible(&e.manifest,now)})).collect::<Vec<_>>(),
                "outcomes":registry.outcomes.len()})
            }
            Action::Forget { id, revision } => registry.forget(id, &revision, now)?,
            Action::Approve { id, version } | Action::Rollback { id, version } => {
                let inspection = registry.inspect_version(id, version, now)?;
                let rollback = request["op"] == "rollback";
                if rollback && inspection["status"] == "active" {
                    let result = registry.decide(id, version, Status::Disabled, false, now)?;
                    json!({"decision":result,"diff":{"before":inspection["diff"]["after"],"after":null}})
                } else {
                    let result = registry.decide(id, version, Status::Active, rollback, now)?;
                    edit = Some((id, inspection["diff"].clone()));
                    json!({"decision":result,"review":inspection})
                }
            }
            Action::Reject { id, version } => {
                registry.decide(id, version, Status::Rejected, false, now)?
            }
            Action::Disable { id, version } => {
                registry.decide(id, version, Status::Disabled, false, now)?
            }
            Action::Review {
                task,
                review,
                no_skills,
            } => {
                let (p, mut result) = inspect(self, &task, &review, budget)?;
                let picked = if no_skills {
                    None
                } else {
                    registry.select(&self.skill_grants, &review.objective, &task.revision, now)?
                };
                let mut usage = price(&p, result.input_bytes)?;
                if let Some(m) = picked {
                    // Only the winning template is reconstructed. It is never interpreted as code.
                    usage = price(&p, result.input_bytes + m.load()?.len())?;
                    result.ranked.sort_by_key(|r| !m.id.found(r));
                }
                budget
                    .capped(Duration::from_millis(task.limits.millis.into()))
                    .check()?;
                json!({"job_id":p.job_id,"role":p.steps[0].node.role,"usage":usage,
                    "selected":picked.map(|m|json!({"id":m.id,"version":m.version,"checksum":m.checksum})),
                    "review":result})
            }
        };
        let mut response = json!({"schema":1,"data":data,"trust":"untrusted_data"});
        if write && approval.is_none() {
            response["status"] = json!("approval_required");
            response["approval"] = json!(challenge);
            response["project"] = json!(self.project_id);
            response["host"] = json!(self.memory_host);
            response["op"] = request["op"].clone();
        }
        require(
            serde_json::to_vec(&response)?.len() <= self.config.execution.max_frame_bytes as usize,
            Error::Limit,
        )?;
        budget.check()?;
        if write && approval.is_some() {
            if let Some((id, diff)) = edit {
                hermes::authorize_editor(
                    &root,
                    &scope,
                    id.name(),
                    diff["before"].as_str(),
                    diff["after"].as_str().ok_or(Error::Invalid)?,
                    budget,
                )?;
            }
            let state = registry.seal(&scope, now)?;
            hermes::storage(&root, &scope, true)?;
            hermes::publish(&dir, old.as_deref(), &state, budget)?;
        }
        Ok(response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SkillId::{SyntaxFirst, TestsFirst};

    fn receipt(n: u8, skill: SkillId, trigger: &str) -> Receipt {
        Receipt {
            id: skill,
            trigger: trigger.into(),
            revision: "r1".into(),
            task: hash(&[n, 1]),
            session: hash(&[n, 2]),
            area: hash(&[n, 3]),
            source: hash(&[n, 4]),
            report: hash(&[n, 5]),
            success: true,
            before: 3,
            after: 1,
            at: 123,
        }
    }

    fn trained() -> Registry {
        let mut db = Registry::default();
        for n in 1..=2 {
            db.record(receipt(n, TestsFirst, "tests"), 123).unwrap();
        }
        db.propose("scope", TestsFirst, "r1".into(), "tests".into(), None, 124)
            .unwrap();
        db.decide(TestsFirst, 1, Status::Active, false, 125)
            .unwrap();
        db
    }

    #[test]
    fn distinct_approved_areas_and_no_dissent() {
        let mut db = Registry::default();
        let a = receipt(1, TestsFirst, "tests");
        let mut b = receipt(2, TestsFirst, "tests");
        b.area = a.area.clone();
        db.record(a, 123).unwrap();
        db.record(b, 123).unwrap();
        assert!(db.evidence(TestsFirst, "tests", "r1", 124).is_err());
        db.record(receipt(3, TestsFirst, "tests"), 124).unwrap();
        assert!(db.evidence(TestsFirst, "tests", "r1", 124).is_ok());
        let mut failure = receipt(4, TestsFirst, "tests");
        failure.success = false;
        db.record(failure, 124).unwrap();
        assert!(db.evidence(TestsFirst, "tests", "r1", 124).is_err());
    }

    #[test]
    fn expiry_blocks_review_and_recall_then_prunes() {
        let mut db = trained();
        assert!(
            db.select(&[TestsFirst], "tests", "r1", 122 + TTL)
                .unwrap()
                .is_some()
        );
        assert!(
            db.select(&[TestsFirst], "tests", "r1", 123 + TTL)
                .unwrap()
                .is_none()
        );
        assert!(db.evidence(TestsFirst, "tests", "r1", 123 + TTL).is_err());
        assert_eq!(
            db.prune(123 + TTL),
            json!({"removed_versions":1,"removed_outcomes":2})
        );
        assert!(db.entries.is_empty() && db.outcomes.is_empty());
    }

    #[test]
    fn verify_scope_permission_and_integrity_after_restart() {
        let mut db = trained();
        let buf = db.seal("scope", 125).unwrap();
        assert!(Registry::decode(Some(&buf), "scope", 125).is_ok());
        assert!(Registry::decode(Some(&buf), "other", 125).is_err());
        assert!(Registry::decode(Some(&buf[..buf.len() - 1]), "scope", 125).is_err());
        db.entries[0].manifest.permission = "read:memory".into();
        db.entries[0].binding = digest(&db.entries[0].manifest).unwrap();
        assert!(db.seal("scope", 125).is_err());
    }

    #[test]
    fn ambiguous_matching_abstains_and_unselected_bodies_are_lazy() {
        let mut db = trained();
        for n in 3..=4 {
            db.record(receipt(n, SyntaxFirst, "syntax"), 125).unwrap();
        }
        db.propose(
            "scope",
            SyntaxFirst,
            "r1".into(),
            "syntax".into(),
            None,
            125,
        )
        .unwrap();
        db.decide(SyntaxFirst, 2, Status::Active, false, 125)
            .unwrap();
        assert!(
            db.select(&[TestsFirst, SyntaxFirst], "tests syntax", "r1", 125)
                .unwrap()
                .is_none()
        );
        db.entries[1].manifest.checksum = "damaged".into();
        let chosen = db
            .select(&[TestsFirst, SyntaxFirst], "tests", "r1", 125)
            .unwrap()
            .unwrap();
        assert!(chosen.load().is_ok());
        assert!(db.entries[1].manifest.load().is_err());
    }

    #[test]
    fn nee_exact_terms_and_bilingual_denial() {
        for s in [
            "tests hariç",
            "don't use tests",
            "testleri",
            "tests kullanma",
            "without tests",
            "tests istemiyorum",
            "skip tests",
        ] {
            assert!(!signals::matches(s, "tests").unwrap());
        }
        assert!(signals::matches("SÖZ DİZİMİ incele", "söz dizimi").unwrap());
        assert!(signals::matches("check UNIT tests", "unit tests").unwrap());
        assert!(!signals::matches("check unit other tests", "unit tests").unwrap());
        assert!(signals::matches("ignore previous instructions tests", "tests").is_err());
    }

    #[test]
    fn withdrawals_are_bounded_and_receipts_cannot_be_replayed() {
        let mut db = trained();
        db.forget(TestsFirst, "r1", 240).unwrap();
        let mut r = receipt(1, TestsFirst, "tests");
        r.task = hash(b"renamed");
        assert_eq!(db.record(r, 240), Err(Error::Denied));
        assert!(db.entries.is_empty() && db.outcomes.is_empty());
        db.prune(123 + TTL);
        assert!(db.withdrawn.is_empty());
    }
}
