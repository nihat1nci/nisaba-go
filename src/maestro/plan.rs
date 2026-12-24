//! Adapted from NEE crates/core/src/{maestro,contracts,team,optimizer,router}.rs
//! at f1b786ca, Apache-2.0. Only host-owned policy can enable concurrent reads.
use super::*;
use std::collections::BTreeSet;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Ord, PartialOrd, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Planner,
    Executor,
    SecurityReviewer,
    BuildFix,
    Verifier,
    Reviewer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Read,
    Candidate,
    Verification,
    External,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Node {
    pub role: Role,
    pub after: Vec<Role>,
    pub scope: Scope,
}

pub fn schedule(nodes: &[Node], workers: usize) -> Result<Vec<Vec<Role>>> {
    require(
        (1..=2).contains(&workers) && (1..=6).contains(&nodes.len()),
        Error::Limit,
    )?;
    let roles: BTreeSet<_> = nodes.iter().map(|n| n.role).collect();
    require(
        roles.len() == nodes.len()
            && nodes.iter().all(|n| {
                n.after.iter().all(|a| roles.contains(a))
                    && n.after.iter().collect::<BTreeSet<_>>().len() == n.after.len()
            }),
        Error::Invalid,
    )?;
    let mut done = BTreeSet::<Role>::new();
    let mut waves = vec![];
    while done.len() < nodes.len() {
        let ready: Vec<_> = nodes
            .iter()
            .filter(|n| !done.contains(&n.role) && n.after.iter().all(|a| done.contains(a)))
            .collect();
        let first = ready.first().ok_or(Error::Conflict)?;
        let wave: Vec<Role> = if first.scope == Scope::Read {
            ready
                .iter()
                .filter(|n| n.scope == Scope::Read)
                .take(workers)
                .map(|n| n.role)
                .collect()
        } else {
            vec![first.role]
        };
        done.extend(&wave);
        waves.push(wave);
    }
    Ok(waves)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Measurement {
    pub samples: u32,
    pub width: u8,
    pub single_ms: u32,
    pub team_ms: u32,
    pub single_pass: u32,
    pub team_pass: u32,
}

impl Measurement {
    fn validate(&self) -> Result<()> {
        require(
            (1..=1_000_000).contains(&self.samples)
                && (2..=8).contains(&self.width)
                && self.single_ms > 0
                && self.team_ms > 0
                && self.single_pass <= self.samples
                && self.team_pass <= self.samples,
            Error::Invalid,
        )
    }

    fn useful(&self) -> bool {
        self.samples >= 5
            && self.team_pass > 0
            && self.team_pass >= self.single_pass
            && 10 * u64::from(self.team_ms) <= 9 * u64::from(self.single_ms)
    }
}

// Only the short index is consulted until a matching grant has been validated.
fn descriptor(id: &str) -> Result<&'static [&'static str]> {
    match id {
        "tests" => Ok(&["test", "tests", "regression"]),
        "impact" => Ok(&["impact", "dependencies", "imports"]),
        "safety" => Ok(&["security", "permissions", "injection"]),
        _ => Err(Error::Denied),
    }
}

pub(crate) fn load(id: &str) -> Result<&'static [&'static str]> {
    match id {
        "tests" => Ok(&[
            "Cite the affected path.",
            "Pair each changed behavior with a regression test.",
        ]),
        "impact" => Ok(&[
            "Cite the affected path.",
            "Trace direct callers and dependencies before editing.",
        ]),
        "safety" => Ok(&[
            "Cite the affected path.",
            "Identify trust boundaries and verify denial cases.",
        ]),
        _ => Err(Error::Denied),
    }
}
fn label(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    Inspect,
    Review,
    Change,
    Publish,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: String,
    pub revision: String,
    pub intent: Intent,
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub limits: Limits,
}

impl Task {
    pub fn decode(value: serde_json::Value) -> Result<Self> {
        require(
            value.is_object() && value.get("limits").is_none_or(|v| v.is_object()),
            Error::Invalid,
        )?;
        Ok(serde_json::from_value(value)?)
    }
    pub(super) fn job_id(&self, core: &Core) -> Result<String> {
        Ok(format!(
            "v1-{}",
            digest(&("maestro-job-v1", &core.project_id, &self.id))?
        ))
    }

    pub(super) fn validate(&self, max_files: u8) -> Result<()> {
        require(label(&self.id) && label(&self.revision), Error::Invalid)?;
        self.limits.validate()?;
        require(self.paths.len() <= usize::from(max_files), Error::Limit)?;
        if matches!(self.intent, Intent::Change | Intent::Publish) {
            require(!self.paths.is_empty(), Error::Invalid)?;
        }
        let mut seen = BTreeSet::new();
        for path in &self.paths {
            require(
                path.len() <= 160
                    && !crate::review::sensitive(path)
                    && path.split('/').count() <= 9
                    && path.split('/').all(|part| {
                        label(part) && !part.ends_with('.') && !crate::device_name(part)
                    })
                    && seen.insert(path.to_ascii_lowercase()),
                Error::Denied,
            )?;
        }
        Ok(())
    }
}

// Derived from contracts.rs. A role never grants its own capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    Context,
    Tool,
    Change,
    Verify,
    External,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Parallel {
    pub consent: bool,
    pub native_delegation: bool,
    pub free_cores: Option<u16>,
    pub available_mib: Option<u32>,
    pub measurement: Measurement,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Model {
    pub id: String,
    pub local: bool,
    pub available: bool,
    pub complex: bool,
    pub estimated_micros: Option<u64>,
    pub latency_ms: u32,
}

/// Trusted host inputs. They cannot be supplied by a JSON task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Profile {
    pub host_id: &'static str,
    pub capabilities: Vec<Capability>,
    pub skills: Vec<&'static str>,
    /// Additional (step, prerequisite) pairs from the existing host task only.
    pub after: Vec<(Role, Role)>,
    pub parallel: Option<Parallel>,
    pub models: Vec<Model>,
    pub private: bool,
    pub max_micros: u64,
}
impl Profile {
    pub fn offline() -> Self {
        Self {
            host_id: "offline-fixtures-v1",
            capabilities: vec![Capability::Context, Capability::Tool, Capability::Verify],
            skills: vec!["tests", "impact", "safety"],
            after: vec![],
            parallel: None,
            models: vec![],
            private: true,
            max_micros: 0,
        }
    }
    fn width(&self, task: &Task) -> Result<(usize, &'static str)> {
        if task.intent == Intent::Inspect {
            return Ok((1, "direct"));
        }
        let Some(p) = &self.parallel else {
            return Ok((1, "single_host"));
        };
        if !p.native_delegation || !p.consent {
            return Ok((1, "no_delegation_grant"));
        }
        if task.limits.agent_calls < 2 {
            return Ok((1, "agent_budget"));
        }
        if p.free_cores.is_none_or(|n| n < 2) || p.available_mib.is_none_or(|n| n < 1024) {
            return Ok((1, "insufficient_capacity"));
        }
        p.measurement.validate()?;
        if p.measurement.width != 2 || !p.measurement.useful() {
            return Ok((1, "insufficient_evidence"));
        }
        Ok((2, "measured_independent_reads"))
    }
    // Adapted from router.rs. Filter by authority, privacy and known cost first.
    fn recommend(&self, task: &Task) -> Option<String> {
        if task.intent == Intent::Inspect {
            return None;
        }
        self.models
            .iter()
            .filter_map(|m| {
                if !m.available
                    || !m.complex
                    || !label(&m.id)
                    || (!m.local && self.private)
                    || m.latency_ms == 0
                    || m.latency_ms > task.limits.millis
                {
                    return None;
                }
                let cost = if m.local {
                    0
                } else {
                    m.estimated_micros
                        .filter(|n| *n > 0 && *n <= self.max_micros)?
                };
                Some((cost, m.latency_ms, &m.id))
            })
            .min()
            .map(|(_, _, id)| id.clone())
    }
}

#[derive(Debug, Serialize)]
pub struct SkillRoute {
    pub id: &'static str,
    pub description: &'static [&'static str],
}
#[derive(Debug, Serialize)]
pub struct Step {
    #[serde(flatten)]
    pub node: Node,
    pub capability: Capability,
    pub supported: bool,
    pub requires_approval: bool,
    pub skill: Option<SkillRoute>,
}
#[derive(Debug, Serialize)]
pub struct Plan {
    pub schema: V1,
    pub job_id: String,
    pub binding: String,
    pub intent: Intent,
    pub paths: Vec<String>,
    pub steps: Vec<Step>,
    pub waves: Vec<Vec<Role>>,
    pub reason: &'static str,
    pub model_recommendation: Option<String>,
    pub limits: Limits,
}
impl Plan {
    pub(super) fn step(&self, role: Role) -> &Step {
        self.steps
            .iter()
            .find(|s| s.node.role == role)
            .expect("validated graph")
    }
}

fn graph(intent: Intent) -> Vec<Node> {
    use Role::*;
    if intent == Intent::Inspect {
        return vec![Node {
            role: Executor,
            after: vec![],
            scope: Scope::Read,
        }];
    }
    let mut nodes = Vec::new();
    let mut add = |role, after, scope| nodes.push(Node { role, after, scope });
    add(Planner, vec![], Scope::Read);
    add(Executor, vec![Planner], Scope::Read);
    add(SecurityReviewer, vec![Planner], Scope::Read);
    let mut analysis = vec![Executor, SecurityReviewer];
    if intent == Intent::Change {
        add(BuildFix, analysis, Scope::Candidate);
        analysis = vec![BuildFix];
    }
    add(Verifier, analysis, Scope::Verification);
    add(
        Reviewer,
        vec![Verifier],
        if intent == Intent::Publish {
            Scope::External
        } else {
            Scope::Read
        },
    );
    nodes
}

fn route(node: Node, profile: &Profile, direct: bool) -> Result<Step> {
    use Role::*;
    let (capability, id) = match (node.role, node.scope) {
        (Executor, Scope::Read) if direct => (Capability::Tool, None),
        (Executor, Scope::Read) => (Capability::Context, Some("impact")),
        (SecurityReviewer, Scope::Read) => (Capability::Context, Some("safety")),
        (Planner | Reviewer, Scope::Read) => (Capability::Context, None),
        (Verifier, Scope::Verification) => (Capability::Verify, Some("tests")),
        (BuildFix, Scope::Candidate) => (Capability::Change, None),
        (Reviewer, Scope::External) => (Capability::External, None),
        _ => return Err(Error::Denied),
    };
    let supported = profile.capabilities.contains(&capability);
    let skill = match id {
        Some(id) if supported && profile.skills.contains(&id) => Some(SkillRoute {
            id,
            description: descriptor(id)?,
        }),
        _ => None,
    };
    let requires_approval = matches!(node.scope, Scope::External | Scope::Candidate);
    Ok(Step {
        node,
        capability,
        supported,
        requires_approval,
        skill,
    })
}

pub fn plan(core: &Core, task: &Task, profile: &Profile) -> Result<Plan> {
    task.validate(core.config().execution.max_files)?;
    require(label(profile.host_id), Error::Invalid)?;
    require(
        profile.models.len() <= 16 && profile.skills.len() <= 3 && profile.capabilities.len() <= 5,
        Error::Limit,
    )?;
    require(profile.after.len() <= 15, Error::Limit)?;
    let mut seen = BTreeSet::new();
    for id in &profile.skills {
        descriptor(id)?;
        require(seen.insert(id), Error::Conflict)?;
    }
    let (width, mut reason) = profile.width(task)?;
    let mut nodes = graph(task.intent);
    for &(target, prerequisite) in &profile.after {
        let step = nodes
            .iter_mut()
            .find(|n| n.role == target)
            .ok_or(Error::Invalid)?;
        step.after.push(prerequisite);
    }
    let waves = schedule(&nodes, width)?;
    if width > 1 && waves.iter().all(|w| w.len() == 1) {
        reason = "ordered_dependencies";
    }
    let steps = nodes
        .into_iter()
        .map(|n| route(n, profile, task.intent == Intent::Inspect))
        .collect::<Result<Vec<_>>>()?;
    let job_id = task.job_id(core)?;
    let binding = digest(&(
        "maestro-spec-v1",
        &job_id,
        task,
        profile,
        &steps,
        &waves,
        core.config(),
    ))?;
    Ok(Plan {
        schema: V1,
        job_id,
        binding,
        intent: task.intent,
        paths: task.paths.clone(),
        steps,
        waves,
        reason,
        model_recommendation: profile.recommend(task),
        limits: task.limits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use Role::*;
    #[test]
    fn rejects_cycles_missing_edges_and_duplicates() {
        let mut nodes = vec![Node {
            role: Planner,
            after: vec![Executor],
            scope: Scope::Read,
        }];
        assert_eq!(schedule(&nodes, 1), Err(Error::Invalid));
        nodes.push(Node {
            role: Executor,
            after: vec![Planner],
            scope: Scope::Read,
        });
        assert_eq!(schedule(&nodes, 1), Err(Error::Conflict));
        nodes[0].after.clear();
        nodes[1].role = Planner;
        assert_eq!(schedule(&nodes, 1), Err(Error::Invalid));
    }
}
