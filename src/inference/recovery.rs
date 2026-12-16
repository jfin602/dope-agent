//! One settled length retry; never a new Ask or a replay of tool execution.

use std::io;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::context::context_budget::ContextBudget;

pub(super) const TURN_TIMEOUT: Duration = Duration::from_secs(240);
pub(super) const RETRY_OUTPUT: usize = 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

pub(super) fn remaining(deadline: Instant) -> io::Result<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|left| !left.is_zero())
        .map(|left| left.min(REQUEST_TIMEOUT))
        .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "Model turn deadline reached"))
}

pub(super) fn raise_output(body: &mut Value, budget: &ContextBudget, deadline: Instant) -> bool {
    if body["max_tokens"]
        .as_u64()
        .is_none_or(|n| n >= RETRY_OUTPUT as u64)
        || deadline.saturating_duration_since(Instant::now()) < REQUEST_TIMEOUT
    {
        return false;
    }
    let mut retry = body.clone();
    retry["max_tokens"] = RETRY_OUTPUT.into();
    let fits = budget
        .max_tokens
        .checked_sub(budget.safety_headroom)
        .and_then(|left| left.checked_sub(RETRY_OUTPUT))
        .is_some_and(|left| serde_json::to_vec(&retry).is_ok_and(|bytes| bytes.len() <= left));
    if fits {
        *body = retry;
    }
    fits
}
