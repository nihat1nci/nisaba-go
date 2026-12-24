//! NEE crates/core/src/governor/policy.rs and compat/python/maestro.py,
//! f1b786ca, Apache-2.0. Reserve an entire wave before dispatch.
use super::*;
pub(crate) struct Steps {
    remaining: u32,
}
impl Steps {
    pub fn new(limit: u32) -> Self {
        Self { remaining: limit }
    }
    pub fn spend(&mut self, n: u32) -> Result<()> {
        self.remaining = self.remaining.checked_sub(n).ok_or(Error::Limit)?;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    pub steps: u32,
    pub tool_calls: u32,
    pub agent_calls: u32,
    pub context_bytes: u32,
    pub millis: u32,
    pub attempts: u8,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            steps: 12,
            tool_calls: 12,
            agent_calls: 0,
            context_bytes: 32768,
            millis: 120000,
            attempts: 2,
        }
    }
}
impl Limits {
    pub(super) fn validate(&self) -> Result<()> {
        require(
            self.steps <= 64
                && self.tool_calls <= 64
                && self.agent_calls <= 8
                && self.context_bytes <= 262144
                && (1..=120000).contains(&self.millis)
                && (1..=3).contains(&self.attempts),
            Error::Limit,
        )
    }
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Usage {
    pub steps: u32,
    pub tool_calls: u32,
    pub agent_calls: u32,
    pub context_bytes: u32,
}
impl Usage {
    pub(super) fn reserve(&mut self, limits: &Limits, count: u32, bytes: u32) -> Result<()> {
        let add = |current, cap, charge| -> Result<u32> {
            let mut budget = Steps::new(cap);
            budget.spend(current)?;
            budget.spend(charge)?;
            Ok(cap - budget.remaining)
        };
        // No partial reservation or refund for an interrupted attempt.
        *self = Self {
            steps: add(self.steps, limits.steps, count)?,
            tool_calls: add(self.tool_calls, limits.tool_calls, count)?,
            agent_calls: add(
                self.agent_calls,
                limits.agent_calls,
                if count > 1 { count } else { 0 },
            )?,
            context_bytes: add(self.context_bytes, limits.context_bytes, bytes)?,
        };
        Ok(())
    }
}
