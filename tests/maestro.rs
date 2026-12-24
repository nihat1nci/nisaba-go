//! Based on NEE f1b786ca (Apache-2.0), maestro.rs, team.rs, tests/test_graph.py,
//! compat/python/test_{maestro,team,team_providers}.py and tests/router.rs.
use Role::*;
use TaskState::*;
use nisaba_core::{Budget, Core, Error, maestro::*};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Barrier, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn root() -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let base = Path::new(env!("CARGO_TARGET_TMPDIR"));
    fs::create_dir_all(base).unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = base.join(format!(
        "Maestro-{}-{now}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&dir).unwrap();
    dir
}
fn task(intent: Intent) -> Task {
    Task {
        id: "local-1".into(),
        revision: "test.rev".into(),
        intent,
        paths: vec!["src/main.rs".into()],
        limits: Limits::default(),
    }
}
fn parallel() -> Parallel {
    Parallel {
        consent: true,
        native_delegation: true,
        free_cores: Some(2),
        available_mib: Some(1024),
        measurement: Measurement {
            samples: 5,
            width: 2,
            single_ms: 100,
            team_ms: 90,
            single_pass: 4,
            team_pass: 4,
        },
    }
}

struct Mock {
    profile: Profile,
    approved: bool,
    calls: Mutex<Vec<(Role, String)>>,
    sync: Option<Barrier>,
    hook: fn(&Call<'_>, &Budget) -> Option<Observation>,
}
impl Mock {
    fn new() -> Self {
        let mut profile = Profile::offline();
        profile.host_id = "test-fixtures-v1";
        profile
            .capabilities
            .extend([Capability::Change, Capability::External]);
        Self {
            profile,
            approved: false,
            calls: Mutex::new(vec![]),
            sync: None,
            hook: |_, _| None,
        }
    }
    fn count(&self, r: Role) -> usize {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(role, _)| *role == r)
            .count()
    }
}
impl Host for Mock {
    fn profile(&self) -> Profile {
        self.profile.clone()
    }
    fn approve(&self, plan: &Plan, step: &Step) -> bool {
        assert!(!plan.binding.is_empty() && step.requires_approval);
        self.approved
    }
    fn perform(&self, call: Call<'_>, budget: &Budget) -> Observation {
        let role = call.step.node.role;
        assert_eq!(call.inputs.len(), call.step.node.after.len());
        assert_eq!(call.step.skill.is_some(), !call.instructions.is_empty());
        if let Some(skill) = &call.step.skill {
            assert!(self.profile.skills.contains(&skill.id));
            assert!(call.instructions[1].contains(match role {
                SecurityReviewer => "trust",
                Verifier => "regression",
                Executor => "callers",
                _ => panic!(),
            }));
        }
        self.calls
            .lock()
            .unwrap()
            .push((role, call.idempotency_key.clone()));
        if call.delegated {
            assert!(matches!(role, Executor | SecurityReviewer));
            if let Some(b) = &self.sync {
                b.wait();
            }
        }
        if let Some(observation) = (self.hook)(&call, budget) {
            return observation;
        }
        if call.step.requires_approval {
            assert!(self.approved && !call.delegated);
            return Observation::Tool {
                exit: 0,
                output: call.idempotency_key.into_bytes(),
            };
        }
        Simulation.perform(call, budget)
    }
}
fn run(core: &Core, task: &Task, host: &dyn Host, mode: Mode) -> Report {
    execute(core, task, host, mode, &core.budget()).unwrap()
}
#[test]
fn direct_one_call_no_workers_and_no_journal() {
    let dir = root();
    let core = Core::open(&dir).unwrap();
    let mut m = Mock::new();
    m.profile.parallel = Some(parallel());
    let mut t = task(Intent::Inspect);
    t.limits.agent_calls = 8;
    let p = plan(&core, &t, &m.profile).unwrap();
    assert_eq!(p.waves, vec![vec![Executor]]);
    assert_eq!(p.reason, "direct");
    assert!(p.steps[0].skill.is_none());
    let r = run(&core, &t, &m, Mode::Ephemeral);
    assert_eq!(r.state, Completed);
    assert_eq!(r.snapshot.usage.steps, 1);
    assert_eq!(r.snapshot.usage.tool_calls, 1);
    assert_eq!(r.snapshot.usage.agent_calls, 0);
    assert_eq!(m.count(Executor), 1);
    assert!(dir.read_dir().unwrap().next().is_none());
}

#[test]
fn single_until_measured_and_only_independent_reads() {
    let core = Core::open(&root()).unwrap();
    let mut t = task(Intent::Change);
    let mut mock = Mock::new();
    mock.profile.parallel = Some(parallel());
    let serial = |t: &Task, p: &Profile| {
        plan(&core, t, p)
            .unwrap()
            .waves
            .iter()
            .all(|w| w.len() == 1)
    };
    assert!(serial(&t, &mock.profile));
    t.limits.agent_calls = 2;
    for i in 0..9 {
        let mut p = parallel();
        match i {
            0 => p.consent = false,
            1 => p.native_delegation = false,
            2 => p.free_cores = None,
            3 => p.available_mib = Some(1023),
            4 => p.free_cores = Some(1),
            5 => p.measurement.samples = 4,
            6 => p.measurement.single_pass = 5,
            7 => p.measurement.team_ms = 91,
            _ => p.measurement.width = 3,
        }
        mock.profile.parallel = Some(p);
        assert!(serial(&t, &mock.profile));
    }
    mock.profile.parallel = Some(parallel());
    let p = plan(&core, &t, &mock.profile).unwrap();
    assert_eq!(
        p.waves,
        vec![
            vec![Planner],
            vec![Executor, SecurityReviewer],
            vec![BuildFix],
            vec![Verifier],
            vec![Reviewer]
        ]
    );
    assert_eq!(p.binding, plan(&core, &t, &mock.profile).unwrap().binding);
    mock.sync = Some(Barrier::new(2));
    mock.approved = true;
    let r = run(&core, &t, &mock, Mode::Checkpoint);
    assert_eq!((r.state, r.snapshot.usage.agent_calls), (Completed, 2));
    assert_eq!(mock.count(BuildFix), 1);
}

#[test]
fn overlapping_writes_are_exclusive_and_invalid_paths_rejected() {
    let mut nodes = vec![
        Node {
            role: Executor,
            after: vec![],
            scope: Scope::Read,
        },
        Node {
            role: BuildFix,
            after: vec![],
            scope: Scope::Candidate,
        },
    ];
    assert_eq!(
        schedule(&nodes, 2).unwrap(),
        vec![vec![Executor], vec![BuildFix]]
    );
    nodes[1].after = vec![Executor, Executor];
    assert_eq!(schedule(&nodes, 1), Err(Error::Invalid));
    for workers in [0, 3, usize::MAX] {
        assert_eq!(schedule(&nodes, workers), Err(Error::Limit))
    }
    let core = Core::open(&root()).unwrap();
    for s in [
        "../secret",
        "C:/src/a",
        "src/main.RS",
        "NUL.txt",
        "a\\b",
        "dir/./a",
        "dir/.git",
        "foo:stream",
    ] {
        let mut t = task(Intent::Change);
        t.paths.push(s.into());
        assert!(plan(&core, &t, &Profile::offline()).is_err(), "{s}");
    }
}

#[test]
fn consent_is_outside_input_and_skills_are_scoped() {
    let core = Core::open(&root()).unwrap();
    let t = task(Intent::Publish);
    let mut m = Mock::new();
    m.profile.skills = vec!["tests"];
    let p = plan(&core, &t, &m.profile).unwrap();
    assert_eq!(
        p.steps
            .iter()
            .filter_map(|s| s.skill.as_ref().map(|r| r.id))
            .collect::<Vec<_>>(),
        vec!["tests"]
    );
    assert_eq!(run(&core, &t, &m, Mode::Checkpoint).state, AwaitingApproval);
    assert_eq!(m.count(Reviewer), 0);
    m.approved = true;
    assert_eq!(run(&core, &t, &m, Mode::Resume).state, Completed);
    assert_eq!(run(&core, &t, &m, Mode::Resume).state, Completed);
    assert_eq!((m.count(Reviewer), m.count(Verifier)), (1, 1));
    assert_eq!(run(&core, &t, &m, Mode::Ephemeral).state, AwaitingApproval);
    assert_eq!(m.count(Reviewer), 1);
    for key in [
        "approved",
        "host",
        "model",
        "checkpoint",
        "agents",
        "skills",
        "program",
    ] {
        let mut v = serde_json::to_value(&t).unwrap();
        v[key] = json!(true);
        assert!(Task::decode(v).is_err())
    }
    assert!(Task::decode(json!(["id", "rev", "inspect"])).is_err());
    assert!(Task::decode(json!({"id":"a","revision":"1","intent":"inspect","limits":[]})).is_err());
    assert!(
        core.decode_task(br#"{"id":"a","id":"b","revision":"1","intent":"inspect"}"#)
            .is_err()
    );
    assert!(Task::decode(Value::Null).is_err());
}

#[test]
fn privacy_availability_and_cost_before_model_recommendation() {
    let core = Core::open(&root()).unwrap();
    let mut p = Profile::offline();
    let t = task(Intent::Review);
    let model = Model {
        id: "cloud".into(),
        available: true,
        complex: true,
        local: false,
        latency_ms: 10,
        estimated_micros: Some(100),
    };
    p.models.push(model.clone());
    p.max_micros = 150;
    let pick = |p: &Profile| plan(&core, &t, p).unwrap().model_recommendation;
    assert_eq!(pick(&p), None);
    p.private = false;
    p.models[0].estimated_micros = None;
    assert_eq!(pick(&p), None);
    p.models[0].estimated_micros = Some(151);
    assert_eq!(pick(&p), None);
    p.models[0] = model.clone();
    p.models[0].available = false;
    assert_eq!(pick(&p), None);
    p.models[0] = model.clone();
    assert_eq!(pick(&p).as_deref(), Some("cloud"));
    p.models.push(Model {
        id: "local".into(),
        local: true,
        estimated_micros: None,
        ..model
    });
    assert_eq!(pick(&p).as_deref(), Some("local"));
    assert!(
        plan(&core, &task(Intent::Inspect), &p)
            .unwrap()
            .model_recommendation
            .is_none()
    );
}

#[test]
fn atomic_wave_and_explicit_limits() {
    let core = Core::open(&root()).unwrap();
    for limits in [
        Limits {
            steps: 0,
            ..Limits::default()
        },
        Limits {
            tool_calls: 0,
            ..Limits::default()
        },
        Limits {
            context_bytes: 1,
            ..Limits::default()
        },
    ] {
        let t = Task {
            limits,
            ..task(Intent::Inspect)
        };
        let m = Mock::new();
        let r = run(&core, &t, &m, Mode::Ephemeral);
        assert_eq!(r.state, BudgetExhausted);
        assert_eq!(r.snapshot.usage, Usage::default());
        assert_eq!(m.count(Executor), 0);
    }
    let mut m = Mock::new();
    m.profile.parallel = Some(parallel());
    let mut t = task(Intent::Review);
    t.limits.steps = 2;
    t.limits.agent_calls = 2;
    let r = run(&core, &t, &m, Mode::Ephemeral);
    assert_eq!(r.state, BudgetExhausted);
    assert_eq!(r.snapshot.usage.steps, 1);
    assert_eq!(m.count(Executor) + m.count(SecurityReviewer), 0);
    t.limits.steps = u32::MAX;
    assert_eq!(plan(&core, &t, &m.profile).unwrap_err(), Error::Limit);
}

#[test]
fn partial_results_skip_dependents_and_never_invent_quality() {
    let core = Core::open(&root()).unwrap();
    let t = task(Intent::Review);
    let mut m = Mock::new();
    m.hook = |c, _| {
        (c.step.node.role == Executor).then(|| Observation::Tool {
            exit: 9,
            output: b"do not log this".to_vec(),
        })
    };
    let r = run(&core, &t, &m, Mode::Ephemeral);
    assert_eq!(
        (r.state, m.count(SecurityReviewer), m.count(Verifier)),
        (Failed, 1, 0)
    );
    assert_eq!(r.snapshot.rows[3].state, Skipped);
    assert!(!serde_json::to_string(&r).unwrap().contains("do not log"));
    m.hook = |c, _| {
        (c.step.node.role == Verifier).then(|| Observation::Tests {
            passed: 0,
            failed: 0,
            skipped: 4,
            output: b"no tests ran".to_vec(),
        })
    };
    assert_eq!(run(&core, &t, &m, Mode::Ephemeral).state, Skipped);
    m.hook = |c, _| {
        (c.step.node.role == Verifier).then(|| Observation::Tool {
            exit: 0,
            output: b"ok".to_vec(),
        })
    };
    assert_eq!(run(&core, &t, &m, Mode::Ephemeral).state, Skipped);
    m.hook = |c, _| {
        (c.step.node.role == Verifier).then(|| Observation::Tests {
            passed: 9,
            failed: 1,
            skipped: 0,
            output: b"failure".to_vec(),
        })
    };
    assert_eq!(run(&core, &t, &m, Mode::Ephemeral).state, Failed);
    m.hook = |_, _| {
        Some(Observation::Tool {
            exit: 0,
            output: vec![0; 32769],
        })
    };
    assert_eq!(run(&core, &t, &m, Mode::Ephemeral).state, BudgetExhausted);
    assert_eq!(m.count(Reviewer), 0);
    assert_eq!(
        run(&core, &task(Intent::Change), &Simulation, Mode::Ephemeral).state,
        Unsupported
    );
}

#[test]
fn cancellation_and_deadline_prevent_later_dispatch() {
    let core = Core::open(&root()).unwrap();
    let t = task(Intent::Review);
    let mut m = Mock::new();
    m.hook = |c, b| {
        if c.step.node.role == Executor {
            b.cancel()
        }
        None
    };
    let result = run(&core, &t, &m, Mode::Checkpoint);
    assert_eq!(result.state, Cancelled);
    assert_eq!(result.snapshot.rows[0].state, Completed);
    assert_eq!(m.count(Verifier), 0);
    assert_eq!(run(&core, &t, &m, Mode::Resume).state, Cancelled);
    assert_eq!(m.count(Executor), 1);
    let expired = Budget::new(Duration::ZERO);
    let m = Mock::new();
    assert_eq!(
        execute(&core, &t, &m, Mode::Ephemeral, &expired)
            .unwrap()
            .state,
        TimedOut
    );
    assert_eq!(m.count(Planner), 0);
    let mut m = Mock::new();
    m.hook = |_, _| {
        std::thread::sleep(Duration::from_millis(12));
        None
    };
    let mut t = t;
    t.limits.millis = 4;
    assert_eq!(run(&core, &t, &m, Mode::Ephemeral).state, TimedOut);
    assert_eq!(m.count(Executor), 0);
}

#[test]
fn transient_reads_are_metered_and_use_stable_claims() {
    let core = Core::open(&root()).unwrap();
    let mut t = task(Intent::Inspect);
    let mut m = Mock::new();
    m.hook = |c, _| (c.attempt == 1).then_some(Observation::Transient);
    let r = run(&core, &t, &m, Mode::Ephemeral);
    assert_eq!((r.state, r.snapshot.usage.steps), (Completed, 2));
    {
        let calls = m.calls.lock().unwrap();
        assert_eq!(calls[0], calls[1]);
    }
    m.hook = |_, _| Some(Observation::Transient);
    assert_eq!(run(&core, &t, &m, Mode::Ephemeral).state, Failed);
    t.limits.steps = 1;
    assert_eq!(run(&core, &t, &m, Mode::Ephemeral).state, BudgetExhausted);
    t.limits.attempts = 4;
    assert_eq!(plan(&core, &t, &m.profile).unwrap_err(), Error::Limit);
}

#[test]
fn plan_execute_verify_resume_and_duplicate_delivery() {
    let dir = root();
    let core = Core::open(&dir).unwrap();
    let t = task(Intent::Change);
    let mut m = Mock::new();
    m.approved = true;
    let p = plan(&core, &t, &m.profile).unwrap();
    let r = run(&core, &t, &m, Mode::OneWave);
    assert_eq!(r.state, Paused);
    assert_eq!(r.snapshot.job_id, p.job_id);
    assert_eq!(r.snapshot.usage.steps, 1);
    assert_eq!(m.count(Planner), 1);
    let mut changed = t.clone();
    changed.revision = "different".into();
    let reopened = Core::open(&dir).unwrap();
    assert_eq!(
        execute(&reopened, &changed, &m, Mode::Resume, &reopened.budget()).unwrap_err(),
        Error::Conflict
    );
    assert_eq!(
        execute(&reopened, &t, &m, Mode::Checkpoint, &reopened.budget()).unwrap_err(),
        Error::Conflict
    );
    let result = run(&reopened, &t, &m, Mode::Resume);
    assert_eq!(result.state, Completed);
    assert_eq!(result.snapshot.usage.steps, 6);
    let verified = result
        .snapshot
        .rows
        .iter()
        .find(|r| r.role == Verifier)
        .unwrap();
    let evidence = verified.evidence.as_ref().unwrap();
    assert_eq!(
        (evidence.passed, evidence.failed, evidence.verdict),
        (6, 0, Verdict::Passed)
    );
    assert_eq!(
        run(&reopened, &t, &m, Mode::Resume).snapshot.seq,
        result.snapshot.seq
    );
    for role in [
        Planner,
        Executor,
        SecurityReviewer,
        BuildFix,
        Verifier,
        Reviewer,
    ] {
        assert_eq!(m.count(role), 1)
    }
    let stored = fs::read_to_string(
        dir.join(".nisaba/maestro")
            .join(format!("{}.json", p.job_id)),
    )
    .unwrap();
    for private in ["src/main.rs", "test.rev", "local-1", "Pair each", "caller"] {
        assert!(!stored.contains(private))
    }
}

#[test]
fn process_death_during_write_never_replays_a_claim() {
    const FLAG: &str = "NISABA_M03_TEST_WORKSPACE";
    let mut m = Mock::new();
    m.approved = true;
    let t = task(Intent::Change);
    if let Ok(name) = std::env::var(FLAG) {
        assert!(
            name.starts_with("Maestro-")
                && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        );
        // Independent launches can inherit the same fixture name. Keep each
        // journal private to the child whose exit the parent observes.
        let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(name)
            .join(std::process::id().to_string());
        fs::create_dir(&path).unwrap();
        let core = Core::open(&path).unwrap();
        m.hook = |c, _| {
            if c.step.node.role == BuildFix {
                std::process::exit(86)
            }
            None
        };
        let _ = run(&core, &t, &m, Mode::Checkpoint);
        panic!("interruption did not occur")
    }
    let dir = root();
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "process_death_during_write_never_replays_a_claim",
        ])
        .env(FLAG, dir.file_name().unwrap())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let dir = dir.join(child.id().to_string());
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(86), "{out:?}");
    let core = Core::open(&dir).unwrap();
    let r = run(&core, &t, &m, Mode::Resume);
    assert_eq!(r.state, Interrupted);
    assert_eq!(r.snapshot.rows[3].attempts, 1);
    assert_eq!(r.snapshot.rows[4].state, Skipped);
    assert!(m.calls.lock().unwrap().is_empty());
    assert_eq!(run(&core, &t, &m, Mode::Resume).state, Interrupted);
}

#[test]
fn sealed_state_and_writer_exclusion() {
    let dir = root();
    let core = Core::open(&dir).unwrap();
    let t = task(Intent::Review);
    let initial = run(&core, &t, &Simulation, Mode::OneWave);
    let store = dir.join(".nisaba/maestro");
    let lock = fs::File::open(store.join("writer.lock")).unwrap();
    lock.try_lock().unwrap();
    let mut other = t.clone();
    other.id = "second".into();
    assert_eq!(
        execute(&core, &other, &Simulation, Mode::Checkpoint, &core.budget()).unwrap_err(),
        Error::Conflict
    );
    drop(lock);
    let path = store.join(format!("{}.json", initial.snapshot.job_id));
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("planned"));
    fs::write(&path, text.replace("planned", "completed")).unwrap();
    assert_eq!(
        execute(&core, &t, &Simulation, Mode::Resume, &core.budget()).unwrap_err(),
        Error::Conflict
    );
    fs::write(&path, b"{").unwrap();
    assert!(execute(&core, &t, &Simulation, Mode::Resume, &core.budget()).is_err());
    let other = Core::open(&root()).unwrap();
    assert!(execute(&other, &t, &Simulation, Mode::Resume, &other.budget()).is_err());
}

#[test]
fn host_can_only_narrow_dependencies() {
    let core = Core::open(&root()).unwrap();
    let mut t = task(Intent::Review);
    t.limits.agent_calls = 2;
    let mut profile = Profile::offline();
    profile.parallel = Some(parallel());
    profile.after.push((Executor, SecurityReviewer));
    let p = plan(&core, &t, &profile).unwrap();
    assert_eq!(p.reason, "ordered_dependencies");
    assert_eq!(p.waves[1], vec![SecurityReviewer]);
    assert_eq!(p.waves[2], vec![Executor]);
    profile.after.push((SecurityReviewer, Executor));
    assert_eq!(plan(&core, &t, &profile).unwrap_err(), Error::Conflict);
    profile.after = vec![(BuildFix, Planner)];
    assert_eq!(plan(&core, &t, &profile).unwrap_err(), Error::Invalid);
    profile.after.clear();
    profile.skills = vec!["safety", "safety"];
    assert_eq!(plan(&core, &t, &profile).unwrap_err(), Error::Conflict);
    profile.skills = vec!["unknown"];
    assert_eq!(plan(&core, &t, &profile).unwrap_err(), Error::Denied);
}

#[test]
fn transient_job_budget_and_claim_survive_resume() {
    let dir = root();
    let core = Core::open(&dir).unwrap();
    let t = task(Intent::Inspect);
    let mut m = Mock::new();
    m.hook = |_, _| Some(Observation::Transient);
    assert_eq!(run(&core, &t, &m, Mode::OneWave).state, Paused);
    let result = run(&core, &t, &m, Mode::Resume);
    assert_eq!(result.state, Failed);
    assert_eq!(result.snapshot.usage.tool_calls, 2);
    assert_eq!(run(&core, &t, &m, Mode::Resume).state, Failed);
    assert_eq!(m.count(Executor), 2);
}

#[test]
fn performance_direct() {
    let core = Core::open(&root()).unwrap();
    let t = task(Intent::Inspect);
    let mut samples = Vec::with_capacity(1000);
    for _ in 0..1000 {
        let start = Instant::now();
        let r = run(&core, &t, &Simulation, Mode::Ephemeral);
        samples.push(start.elapsed().as_nanos());
        assert!(r.simulated && !r.persisted);
        assert_eq!(
            (
                r.state,
                r.snapshot.usage.steps,
                r.snapshot.usage.agent_calls
            ),
            (Completed, 1, 0)
        );
    }
    samples.sort_unstable();
    println!(
        "MAESTRO_DIRECT n=1000 p50_ns={} p95_ns={} calls=1 delegated=0",
        samples[499], samples[949]
    );
}
