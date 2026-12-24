//! Local Nisaba boundary. Host-scoped memory is explicitly opt-in.
// Adapted from NEE lib.rs, app.rs and contracts.rs at f1b786ca (Apache-2.0).
pub mod cli;
mod config;
mod error;
mod files;
mod hermes;
mod inventory;
pub mod maestro;
pub mod mcp;
mod repo;
mod review;
mod types;
mod wire;

pub use config::{Config, Execution};
use error::require;
pub use error::{Error, Result};
pub use review::{Evaluation, Report, Review};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
pub use types::{ProjectId, V1};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn device_name(part: &str) -> bool {
    let stem = part
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_lowercase();
    matches!(
        stem.as_str(),
        "aux" | "prn" | "con" | "nul" | "conin$" | "conout$"
    ) || stem
        .strip_prefix("lpt")
        .or_else(|| stem.strip_prefix("com"))
        .is_some_and(|n| {
            n.len() == 1 && n.as_bytes()[0].is_ascii_digit() || matches!(n, "¹" | "²" | "³")
        })
}

/// A request-scoped deadline and cancellation handle, shared with the stdio reader.
#[derive(Clone, Debug)]
pub struct Budget {
    start: Instant,
    timeout: Duration,
    cancelled: Arc<AtomicBool>,
}
impl Budget {
    pub fn new(timeout: Duration) -> Self {
        Self {
            start: Instant::now(),
            timeout,
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }
    fn capped(&self, timeout: Duration) -> Self {
        Self {
            timeout: self.timeout.min(timeout),
            ..self.clone()
        }
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release)
    }
    pub fn check(&self) -> Result<()> {
        require(!self.cancelled.load(Ordering::Acquire), Error::Cancelled)?;
        require(self.start.elapsed() < self.timeout, Error::Timeout)
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Support {
    Supported,
    Unsupported,
}

#[derive(Debug, Serialize)]
pub struct Capabilities {
    pub local_inventory: Support,
    pub mcp_stdio: Support,
    pub python_ast: Support,
    pub codex_local: Support,
    pub codex_cloud: Support,
    pub claude_code: Support,
    pub gemini_cli: Support,
    pub maestro: Support,
    pub native_delegation: Support,
    pub hermes: Support,
}
#[derive(Debug, Serialize)]
pub struct DoctorReport {
    pub schema: V1,
    pub version: &'static str,
    pub ready: bool,
    pub runtime: &'static str,
    pub os: &'static str,
    pub arch: &'static str,
    pub project_id: ProjectId,
    pub limits: Execution,
    pub python_required: bool,
    pub network: bool,
    pub project_execution: bool,
    pub telemetry: bool,
    pub capabilities: Capabilities,
}
#[derive(Debug, Serialize)]
pub struct Readiness {
    pub schema: V1,
    pub ready: bool,
    pub project_id: ProjectId,
}
#[derive(Debug)]
pub enum Request<'a> {
    Doctor,
    Readiness,
    Inventory(&'a [u8]),
    Review(Review),
    Evaluate,
    Plan(maestro::Task),
    Simulate(maestro::Task, maestro::Mode),
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum Reply {
    Doctor(DoctorReport),
    Readiness(Readiness),
    Inventory { schema: V1, total: u16 },
    Review(Report),
    Evaluation(Evaluation),
    Plan(maestro::Plan),
    Simulation(maestro::Report),
}

#[derive(Debug)]
pub struct Core {
    project_id: ProjectId,
    root: std::path::PathBuf,
    config: Config,
    memory_host: Option<String>,
    skill_grants: Vec<maestro::SkillId>,
    context_enabled: bool,
    mcp_direct: bool,
    mcp_compact: bool,
    repo: Option<repo::Repository>,
}
impl Core {
    /// Bind once to a trusted directory. No later RPC can select a different root.
    pub fn open(root: &Path) -> Result<Self> {
        files::directory(root)?;
        let path = root.canonicalize()?;
        let hash = Sha256::digest(path.as_os_str().as_encoded_bytes());
        let project_id = format!("{hash:x}")[..32].to_owned().try_into()?;
        let config = Config::load(root)?;
        Ok(Self {
            project_id,
            config,
            root: root.to_owned(),
            memory_host: None,
            skill_grants: Vec::new(),
            context_enabled: false,
            mcp_direct: false,
            mcp_compact: false,
            repo: None,
        })
    }
    pub fn decode_task(&self, input: &[u8]) -> Result<maestro::Task> {
        require(
            input.len() <= self.config.execution.max_frame_bytes as usize,
            Error::Limit,
        )?;
        maestro::Task::decode(wire::decode(input)?)
    }
    pub fn config(&self) -> &Config {
        &self.config
    }
    pub fn budget(&self) -> Budget {
        Budget::new(Duration::from_millis(
            self.config.execution.timeout_ms.into(),
        ))
    }
    pub fn execute(&self, request: Request<'_>, budget: &Budget) -> Result<Reply> {
        use Support::*;
        budget.check()?;
        let ready = || -> Result<bool> {
            Ok(inventory::inventory_total(br#"{"apples":2,"pears":3}"#)? == 5)
        };
        let result = match request {
            Request::Doctor => Reply::Doctor(DoctorReport {
                schema: V1,
                version: VERSION,
                ready: ready()?,
                runtime: "rust",
                os: std::env::consts::OS,
                arch: std::env::consts::ARCH,
                project_id: self.project_id.clone(),
                limits: self.config.execution.clone(),
                python_required: false,
                network: false,
                project_execution: false,
                telemetry: false,
                capabilities: Capabilities {
                    local_inventory: Supported,
                    mcp_stdio: Supported,
                    python_ast: Unsupported,
                    codex_local: Unsupported,
                    codex_cloud: Unsupported,
                    claude_code: Unsupported,
                    gemini_cli: Unsupported,
                    maestro: Supported,
                    native_delegation: Unsupported,
                    hermes: if self.memory_host.is_some()
                        && self
                            .memory_action(serde_json::json!({"op":"status"}), None, budget)
                            .is_ok()
                    {
                        Supported
                    } else {
                        Unsupported
                    },
                },
            }),
            Request::Readiness => Reply::Readiness(Readiness {
                schema: V1,
                ready: ready()?,
                project_id: self.project_id.clone(),
            }),
            Request::Inventory(data) => {
                require(
                    data.len() <= self.config.execution.max_frame_bytes as usize,
                    Error::Limit,
                )?;
                Reply::Inventory {
                    schema: V1,
                    total: inventory::inventory_total(data)?,
                }
            }
            Request::Review(input) => {
                Reply::Review(input.run(self.config.execution.max_files, budget)?)
            }
            Request::Evaluate => Reply::Evaluation(review::evaluate(budget)?),
            Request::Plan(task) => {
                Reply::Plan(maestro::plan(self, &task, &maestro::Profile::offline())?)
            }
            Request::Simulate(task, mode) => Reply::Simulation(maestro::execute(
                self,
                &task,
                &maestro::Simulation,
                mode,
                budget,
            )?),
        };
        budget.check()?;
        Ok(result)
    }
}
