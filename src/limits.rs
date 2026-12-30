//! Keep both allowances from the same event. The log contains no account ID.
use serde::{Deserialize, Serialize};

const GRACE: i64 = 15 * 60_000;
const JITTER: i64 = 60_000;

#[derive(Debug, Deserialize)]
pub struct Window {
    window_minutes: Option<i64>,
    used_percent: Option<f64>,
    resets_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct Limits {
    limit_id: Option<String>,
    plan_type: Option<String>,
    primary: Option<Window>,
    secondary: Option<Window>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Quota {
    pub time: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short: Option<(f64, i64)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub week: Option<(f64, i64)>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Candidate {
    plan: String,
    reset: i64,
    quota: Quota,
}

pub fn record(history: &mut Vec<Candidate>, limits: Limits, time: i64) {
    if matches!(limits.limit_id.as_deref(), Some(id) if !id.is_empty() && id!="codex") {
        return;
    }
    let mut q = Quota {
        time,
        ..Quota::default()
    };
    for w in [limits.primary, limits.secondary].into_iter().flatten() {
        let (Some(minutes @ (300 | 10080)), Some(used), Some(reset)) = (
            w.window_minutes,
            w.used_percent,
            w.resets_at.and_then(|t| t.checked_mul(1000)),
        ) else {
            continue;
        };
        if reset <= time || reset > time + minutes * 60_000 + JITTER {
            continue;
        }
        let part = Some(((100.0 - used).clamp(0., 100.), reset));
        if minutes == 300 {
            q.short = part;
        } else {
            q.week = part;
        }
    }
    let Some((_, reset)) = q.week.or(q.short) else {
        return;
    };
    let plan = limits.plan_type.unwrap_or_default();
    let latest = history
        .iter()
        .map(|c| c.quota.time)
        .max()
        .unwrap_or(time)
        .max(time);
    if time < latest - GRACE {
        return;
    }
    history.retain(|c| c.quota.time >= latest - GRACE);
    if let Some(c) = history
        .iter_mut()
        .find(|c| c.plan == plan && c.reset == reset && c.quota.week.is_some() == q.week.is_some())
    {
        if c.quota.time <= time {
            c.quota = q;
        }
    } else {
        history.push(Candidate {
            plan,
            reset,
            quota: q,
        });
    }
}

pub fn select(candidates: &[&Candidate]) -> Option<Quota> {
    let latest = candidates.iter().rev().max_by_key(|x| x.quota.time)?;
    let recent = candidates.iter().filter(|x| {
        x.plan == latest.plan
            && x.quota.week.is_some() == latest.quota.week.is_some()
            && x.quota.time >= latest.quota.time - GRACE
            && x.reset > latest.quota.time
    });
    let reset = recent.clone().map(|x| x.reset).max()?;
    let chosen = recent
        .rev()
        .filter(|x| x.reset >= reset - JITTER)
        .max_by_key(|x| x.quota.time)?;
    Some(chosen.quota.clone())
}
