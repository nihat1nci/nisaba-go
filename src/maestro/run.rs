//! Port of NEE graph.py and maestro.py at f1b786ca, Apache-2.0.
//! A wave is durable before dispatch. An ambiguous write is never retried.
use super::*;
use TaskState::*;
use journal::Journal;
use std::time::Duration;

struct Run<'a> {
    plan: &'a Plan,
    profile: Profile,
    budget: Budget,
    snapshot: Snapshot,
    journal: Option<Journal>,
}
impl Run<'_> {
    fn persist(&mut self) -> Result<()> {
        if let Some(writer) = &mut self.journal {
            require(self.snapshot.seq < 64, Error::Limit)?;
            self.snapshot.seq += 1;
            writer.save(&self.snapshot)?;
        }
        Ok(())
    }

    fn stop(&mut self, state: TaskState) -> Result<()> {
        for row in &mut self.snapshot.rows {
            if matches!(row.state, Planned | Running) {
                row.transition(state)?
            }
        }
        self.persist()
    }

    fn guard(&self, host: &dyn Host) -> Result<()> {
        self.budget.check()?;
        require(now_ms()? < self.snapshot.deadline_ms, Error::Timeout)?;
        require(host.profile() == self.profile, Error::Denied)
    }

    fn recover(&mut self) -> Result<()> {
        for row in &mut self.snapshot.rows {
            if row.state == Running {
                let step = self.plan.step(row.role);
                let retry = !step.requires_approval && row.attempts < self.plan.limits.attempts;
                row.transition(if retry { Planned } else { Interrupted })?;
            } else if row.state == AwaitingApproval {
                row.transition(Planned)?;
            }
        }
        Ok(())
    }

    fn ready(&mut self, roles: &[Role]) -> Result<Vec<Role>> {
        let mut available = vec![];
        for &role in roles {
            if self.snapshot.row(role).state != Planned {
                continue;
            }
            let step = self.plan.step(role);
            let blocked = step
                .node
                .after
                .iter()
                .any(|&a| self.snapshot.row(a).state != Completed);
            if blocked {
                self.snapshot.row_mut(role).transition(Skipped)?
            } else if !step.supported {
                self.snapshot.row_mut(role).transition(Unsupported)?
            } else {
                available.push(role)
            }
        }
        Ok(available)
    }

    fn dispatch(&mut self, host: &dyn Host, roles: &[Role]) -> Result<bool> {
        self.guard(host)?;
        let mut calls = Vec::new();
        let mut bytes = 0u32;
        for &role in roles {
            let step = self.plan.step(role);
            let inputs = step
                .node
                .after
                .iter()
                .map(|&a| self.snapshot.row(a).evidence.clone().ok_or(Error::Conflict))
                .collect::<Result<Vec<_>>>()?;
            let instructions = match &step.skill {
                Some(s) => plan::load(s.id)?,
                None => &[],
            };
            let attempt = self.snapshot.row(role).attempts + 1;
            require(attempt <= self.plan.limits.attempts, Error::Limit)?;
            let idempotency_key = digest(&("node-v1", &self.plan.binding, role))?;
            let size = serde_json::to_vec(&(
                self.plan,
                role,
                &idempotency_key,
                &inputs,
                instructions,
                attempt,
            ))?
            .len();
            bytes = bytes
                .checked_add(u32::try_from(size).map_err(|_| Error::Limit)?)
                .ok_or(Error::Limit)?;
            calls.push(Call {
                plan: self.plan,
                step,
                inputs,
                instructions,
                idempotency_key,
                attempt,
                delegated: roles.len() > 1,
            });
        }
        let mut reserved = self.snapshot.usage;
        reserved.reserve(&self.plan.limits, roles.len() as u32, bytes)?;
        for call in &calls {
            if call.step.requires_approval {
                let granted = self.journal.is_some() && host.approve(self.plan, call.step);
                self.guard(host)?;
                if !granted {
                    self.snapshot
                        .row_mut(call.step.node.role)
                        .transition(AwaitingApproval)?;
                    self.persist()?;
                    return Ok(false);
                }
            }
        }
        self.guard(host)?;
        self.snapshot.usage = reserved;
        for &role in roles {
            let row = self.snapshot.row_mut(role);
            row.transition(Running)?;
            row.attempts += 1;
        }
        self.persist()?;
        self.guard(host)?;
        let budget = &self.budget;
        let observations = if calls.len() == 1 {
            vec![host.perform(calls.remove(0), budget)]
        } else {
            std::thread::scope(|s| {
                let handles: Vec<_> = calls
                    .into_iter()
                    .map(|c| {
                        s.spawn(move || {
                            if budget.check().is_err() {
                                return Observation::Unavailable;
                            }
                            host.perform(c, budget)
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .map(|h| h.join().unwrap_or(Observation::Unavailable))
                    .collect()
            })
        };
        // Never dispatch a subsequent wave on a cancelled or late response.
        self.guard(host)?;
        for (&role, observed) in roles.iter().zip(observations) {
            let step = self.plan.step(role);
            let row = self.snapshot.row_mut(role);
            let next = match observed {
                Observation::Unavailable => Unsupported,
                Observation::Transient if step.requires_approval => Interrupted,
                Observation::Transient if row.attempts < self.plan.limits.attempts => Planned,
                Observation::Transient => Failed,
                _ => {
                    let evidence = Evidence::capture(observed, role == Role::Verifier)?;
                    let state = match evidence.verdict {
                        Verdict::Passed => Completed,
                        Verdict::Failed => Failed,
                        Verdict::Skipped => Skipped,
                    };
                    row.evidence = Some(evidence);
                    state
                }
            };
            row.transition(next)?;
        }
        self.persist()?;
        Ok(true)
    }
    fn drive(&mut self, host: &dyn Host, one_wave: bool) -> Result<()> {
        for wave in &self.plan.waves {
            loop {
                let roles = self.ready(wave)?;
                if roles.is_empty() {
                    break;
                }
                if !self.dispatch(host, &roles)? || one_wave {
                    return Ok(());
                }
            }
        }
        self.persist()
    }
}

/// Plan and run under trusted host policy. Durable writes are opt-in, never
/// available through a task field. Resuming requires the exact original binding.
pub fn execute(
    core: &Core,
    task: &Task,
    host: &dyn Host,
    mode: Mode,
    budget: &Budget,
) -> Result<Report> {
    let profile = host.profile();
    let spec = plan(core, task, &profile)?;
    let mut journal = if mode == Mode::Ephemeral {
        None
    } else {
        budget.check()?;
        Some(Journal::open(core, &spec, mode == Mode::Resume)?)
    };
    let snapshot = match &mut journal {
        Some(writer) if mode == Mode::Resume => writer.load(&spec)?,
        _ => Snapshot::new(&spec, &profile)?,
    };
    require(snapshot.host == profile.host_id, Error::Conflict)?;
    let remaining = snapshot.deadline_ms.saturating_sub(now_ms()?);
    let mut run = Run {
        plan: &spec,
        profile,
        snapshot,
        journal,
        budget: budget.capped(Duration::from_millis(remaining)),
    };
    let state = run.snapshot.status();
    if mode != Mode::Resume || matches!(state, Running | Paused | AwaitingApproval) {
        if mode == Mode::Resume {
            run.recover()?
        } else {
            run.persist()?
        }
        match run.drive(host, mode == Mode::OneWave) {
            Ok(()) => {}
            Err(Error::Cancelled) => run.stop(Cancelled)?,
            Err(Error::Timeout) => run.stop(TimedOut)?,
            Err(Error::Limit) => run.stop(BudgetExhausted)?,
            Err(e) => return Err(e),
        }
    }
    Ok(Report {
        state: run.snapshot.status(),
        simulated: run.profile.host_id == "offline-fixtures-v1",
        persisted: run.journal.is_some(),
        snapshot: run.snapshot,
    })
}
