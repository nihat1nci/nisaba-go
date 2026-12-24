//! Host-neutral Maestro coordinator. Adapted from NEE f1b786ca, Apache-2.0,
//! contracts.rs, graph.py and compat/python/{maestro,maestro_journal,maestro_team}.py.
pub(crate) mod context;
mod journal;
mod learning;
mod signals;
pub use learning::SkillId;
mod ledger;
mod plan;
mod run;
use crate::{Budget, Core, Error, Result, V1, require};
pub use ledger::{Limits, Usage};
pub use plan::{
    Capability, Intent, Measurement, Model, Node, Parallel, Plan, Profile, Role, Scope, SkillRoute,
    Step, Task, plan, schedule,
};
pub use run::execute;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn digest(value: &impl Serialize) -> Result<String> {
    Ok(hash(&serde_json::to_vec(value)?))
}
fn now_ms() -> Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::Storage)?
        .as_millis()
        .try_into()
        .map_err(|_| Error::Storage)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Ephemeral,
    Checkpoint,
    OneWave,
    Resume,
}

/// Only trusted host code supplies grants, approval and observed tool results.
/// Do not infer authority from user text, cached results or request fields.
pub trait Host: Sync {
    fn profile(&self) -> Profile;
    fn approve(&self, _plan: &Plan, _step: &Step) -> bool {
        false
    }
    fn perform(&self, call: Call<'_>, budget: &Budget) -> Observation;
}
pub struct Call<'a> {
    pub plan: &'a Plan,
    pub step: &'a Step,
    pub instructions: &'static [&'static str],
    pub idempotency_key: String,
    pub inputs: Vec<Evidence>,
    pub attempt: u8,
    pub delegated: bool,
}
pub enum Observation {
    Tool {
        exit: i32,
        output: Vec<u8>,
    },
    Tests {
        passed: u32,
        failed: u32,
        skipped: u32,
        output: Vec<u8>,
    },
    Transient,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    Planned,
    Running,
    Completed,
    Failed,
    Skipped,
    Unsupported,
    AwaitingApproval,
    Cancelled,
    TimedOut,
    BudgetExhausted,
    Interrupted,
    Paused,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Passed,
    Failed,
    Skipped,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub verdict: Verdict,
    pub sha256: String,
    pub bytes: usize,
    pub exit: Option<i32>,
    pub passed: u32,
    pub failed: u32,
    pub skipped: u32,
}
impl Evidence {
    fn capture(result: Observation, verify: bool) -> Result<Self> {
        let (output, exit, passed, failed, skipped) = match result {
            Observation::Tool { exit, output } => (output, Some(exit), 0, 0, 0),
            Observation::Tests {
                passed,
                failed,
                skipped,
                output,
            } => (output, None, passed, failed, skipped),
            _ => return Err(Error::Unavailable),
        };
        require(output.len() <= 32768, Error::Limit)?;
        let verdict = if failed > 0 || exit.is_some_and(|n| n != 0) {
            Verdict::Failed
        } else if output.is_empty()
            || skipped > 0
            || (verify && exit.is_some())
            || (exit.is_none() && passed == 0)
        {
            Verdict::Skipped
        } else {
            Verdict::Passed
        };
        Ok(Self {
            verdict,
            sha256: hash(&output),
            bytes: output.len(),
            exit,
            passed,
            failed,
            skipped,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultRow {
    pub role: Role,
    pub state: TaskState,
    pub attempts: u8,
    pub evidence: Option<Evidence>,
}
impl ResultRow {
    fn transition(&mut self, next: TaskState) -> Result<()> {
        use TaskState::*;
        let valid = matches!(
            (self.state, next),
            (
                Planned,
                Running
                    | Skipped
                    | Unsupported
                    | AwaitingApproval
                    | Cancelled
                    | TimedOut
                    | BudgetExhausted
            ) | (
                Running,
                Completed
                    | Failed
                    | Planned
                    | Skipped
                    | Cancelled
                    | TimedOut
                    | BudgetExhausted
                    | Interrupted
                    | Unsupported
            ) | (AwaitingApproval, Planned)
        );
        require(valid, Error::Conflict)?;
        self.state = next;
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub schema: V1,
    pub job_id: String,
    pub binding: String,
    pub host: String,
    pub seq: u32,
    pub deadline_ms: u64,
    pub usage: Usage,
    pub rows: Vec<ResultRow>,
}
impl Snapshot {
    fn new(plan: &Plan, profile: &Profile) -> Result<Self> {
        let rows = plan
            .steps
            .iter()
            .map(|s| ResultRow {
                role: s.node.role,
                state: TaskState::Planned,
                attempts: 0,
                evidence: None,
            })
            .collect();
        Ok(Self {
            schema: V1,
            job_id: plan.job_id.clone(),
            binding: plan.binding.clone(),
            host: profile.host_id.to_string(),
            seq: 0,
            deadline_ms: now_ms()?
                .checked_add(u64::from(plan.limits.millis))
                .ok_or(Error::Limit)?,
            usage: Usage::default(),
            rows,
        })
    }
    fn row(&self, role: Role) -> &ResultRow {
        self.rows
            .iter()
            .find(|r| r.role == role)
            .expect("validated role")
    }
    fn row_mut(&mut self, role: Role) -> &mut ResultRow {
        self.rows
            .iter_mut()
            .find(|r| r.role == role)
            .expect("validated role")
    }
    fn validate(&self, plan: &Plan) -> Result<()> {
        require(
            self.schema == V1
                && self.binding == plan.binding
                && self.job_id == plan.job_id
                && (1..=64).contains(&self.seq)
                && self.rows.len() == plan.steps.len(),
            Error::Conflict,
        )?;
        let mut total = 0;
        for (row, step) in self.rows.iter().zip(&plan.steps) {
            require(
                row.role == step.node.role && row.attempts <= plan.limits.attempts,
                Error::Conflict,
            )?;
            total += u32::from(row.attempts);
            if row.state == TaskState::Completed {
                require(
                    row.attempts > 0
                        && row.evidence.as_ref().is_some_and(|e| {
                            e.verdict == Verdict::Passed
                                && e.failed == 0
                                && e.bytes > 0
                                && e.bytes <= 32768
                                && e.sha256.len() == 64
                                && (step.node.role != Role::Verifier || e.passed > 0)
                        }),
                    Error::Conflict,
                )?;
            }
        }
        for step in &plan.steps {
            if self.row(step.node.role).attempts > 0 {
                require(
                    step.node
                        .after
                        .iter()
                        .all(|&a| self.row(a).state == TaskState::Completed),
                    Error::Conflict,
                )?;
            }
        }
        require(
            total == self.usage.steps && total == self.usage.tool_calls,
            Error::Conflict,
        )?;
        let mut check = self.usage;
        check.reserve(&plan.limits, 0, 0)
    }
    fn status(&self) -> TaskState {
        use TaskState::*;
        for state in [
            Running,
            AwaitingApproval,
            Planned,
            Interrupted,
            Cancelled,
            TimedOut,
            BudgetExhausted,
            Failed,
            Unsupported,
            Skipped,
        ] {
            if self.rows.iter().any(|r| r.state == state) {
                return if state == Planned { Paused } else { state };
            }
        }
        if self.rows.iter().all(|r| r.state == Completed) {
            Completed
        } else {
            Running
        }
    }
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub state: TaskState,
    pub simulated: bool,
    pub persisted: bool,
    pub snapshot: Snapshot,
}

/// The CLI and MCP use this offline host only. No project files, child processes
/// or external services are used to generate these synthetic fixture results.
pub struct Simulation;
impl Host for Simulation {
    fn profile(&self) -> Profile {
        Profile::offline()
    }
    fn perform(&self, call: Call<'_>, budget: &Budget) -> Observation {
        use Role::*;
        let result = match call.step.node.role {
            Planner => serde_json::to_vec(&call.plan.waves).ok(),
            Executor => crate::inventory::inventory_total(br#"{"apples":2,"pears":3}"#)
                .ok()
                .filter(|&n| n == 5)
                .map(|n| n.to_string().into_bytes()),
            SecurityReviewer => crate::Config::parse(b"[security]\nnetwork='allow'")
                .err()
                .filter(|e| *e == Error::Denied)
                .and_then(|e| serde_json::to_vec(&e).ok()),
            Verifier => {
                let Ok(e) = crate::review::evaluate(budget) else {
                    return Observation::Unavailable;
                };
                let passed = e.cases.iter().filter(|c| c.candidate && c.safe).count() as u32;
                return Observation::Tests {
                    passed,
                    failed: e.cases.len() as u32 - passed,
                    skipped: 0,
                    output: serde_json::to_vec(&e).unwrap_or_default(),
                };
            }
            Reviewer if !call.step.requires_approval => {
                serde_json::to_vec(&call.step.node.after).ok()
            }
            BuildFix | Reviewer => return Observation::Unavailable,
        };
        Observation::Tool {
            exit: if result.is_some() { 0 } else { 1 },
            output: result.unwrap_or_default(),
        }
    }
}
