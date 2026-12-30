//! Stable, compact wire format shared with the existing WebView.
use crate::{
    index::{Index, Stats},
    limits::{self, Quota},
    timing::Timings,
};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Debug, PartialEq, Serialize)]
pub struct Row(
    pub i64,
    pub usize,
    pub usize,
    pub usize, // time, session, turn, step
    pub String,
    pub u64,
    pub u64,
    pub u64,
    pub u64, // model, input, cached, output, reasoning
    pub u64,
    pub u64,
    pub u64, // estimated TTFT, generation time, turn TTFT
    pub String,
    pub u64,
    pub u8,
    pub bool, // effort, writes, estimated, cache known
);
pub type SessionLabel = (String, String, u64, String, String);

#[derive(Debug, PartialEq, Serialize)]
pub struct Snapshot {
    pub rows: Vec<Row>,
    pub sessions: Vec<SessionLabel>,
    pub quota: Option<Quota>,
    pub loading: bool,
    pub failed: usize,
}

#[derive(Default)]
pub struct Reporter {
    pub timings: Timings,
    turns: HashMap<String, usize>,
}

impl Reporter {
    pub fn snapshot(&mut self, index: &Index, loading: bool) -> Snapshot {
        let mut candidates = Vec::new();
        let mut seen = HashSet::new();
        let mut quota_sessions = HashSet::new();
        let mut sessions = vec![];
        let mut rows = Vec::with_capacity(index.sessions().map(|f| f.calls.len()).sum());
        for file in index.sessions() {
            let s = &file.state;
            candidates.extend(s.quotas.iter());
            if file.calls.is_empty() {
                continue;
            }
            let sid = sessions.len();
            if !s.quotas.is_empty() {
                quota_sessions.insert(sid);
            }
            sessions.push((
                s.project.clone(),
                s.suffix.clone(),
                s.context,
                index.titles.get(&s.id).cloned().unwrap_or_default(),
                s.view_key.clone(),
            ));
            let mut previous = 0;
            for (step, x) in file.calls.iter().enumerate() {
                let prev = previous;
                previous = x.t;
                if !seen.insert(x.id.as_str()) {
                    continue;
                }
                let next = self.turns.len();
                let turn = if let Some(&id) = self.turns.get(&x.turn) {
                    id
                } else {
                    self.turns.insert(x.turn.clone(), next);
                    next
                };
                let (tt, generation) = self.timings.measure(&s.id, &x.turn, x.t, prev);
                rows.push(Row(
                    x.t,
                    sid,
                    turn,
                    step + 1,
                    x.model.clone(),
                    x.input,
                    x.cached,
                    x.output,
                    x.reasoning,
                    tt,
                    generation,
                    s.first.get(&x.turn).copied().unwrap_or_default(),
                    x.effort.clone(),
                    x.written,
                    u8::from(!s.exact),
                    x.known,
                ));
            }
        }
        rows.sort_by_key(|r| std::cmp::Reverse(r.0));
        let mut quota = limits::select(&candidates);
        if let (Some(last), Some(q)) = (rows.first(), &quota)
            && last.0 > q.time
            && !quota_sessions.contains(&last.1)
        {
            quota = None;
        }
        Snapshot {
            rows,
            sessions,
            quota,
            loading,
            failed: index.stats.failed,
        }
    }
}

impl Snapshot {
    /// Send only the changed range. A version mismatch causes the UI to request a full snapshot.
    pub fn message(&self, previous: Option<&Self>, version: u64) -> serde_json::Result<String> {
        #[derive(Serialize)]
        struct Packet<'a> {
            version: u64,
            base: Option<u64>,
            start: usize,
            remove: usize,
            rows: &'a [Row],
            sessions: &'a [SessionLabel],
            quota: &'a Option<Quota>,
            loading: bool,
            failed: usize,
        }
        let mut start = 0;
        let mut end = self.rows.len();
        let mut remove = 0;
        if let Some(old) = previous {
            start = self
                .rows
                .iter()
                .zip(&old.rows)
                .take_while(|(a, b)| a == b)
                .count();
            let same_end = self.rows[start..]
                .iter()
                .rev()
                .zip(old.rows[start..].iter().rev())
                .take_while(|(a, b)| a == b)
                .count();
            end -= same_end;
            remove = old.rows.len() - start - same_end;
        }
        serde_json::to_string(&Packet {
            version,
            base: previous.map(|_| version - 1),
            start,
            remove,
            rows: &self.rows[start..end],
            sessions: &self.sessions,
            quota: &self.quota,
            loading: self.loading,
            failed: self.failed,
        })
    }

    /// Aggregate diagnostics only. Never return names, paths, prompts or request identifiers.
    pub fn summary(&self, stats: &Stats, elapsed_ms: u128) -> serde_json::Value {
        let mut input = 0u64;
        let mut cached = 0u64;
        let mut output = 0u64;
        let mut reasoning = 0u64;
        let mut estimated = 0;
        let mut timed = 0;
        let mut turns = HashSet::new();
        for row in &self.rows {
            input = input.saturating_add(row.5);
            cached = cached.saturating_add(row.6);
            output = output.saturating_add(row.7);
            reasoning = reasoning.saturating_add(row.8);
            estimated += row.14 as usize;
            timed += usize::from(row.10 > 0);
            turns.insert(row.2);
        }
        serde_json::json!({"version":env!("CARGO_PKG_VERSION"),"records":self.rows.len(),"sessions":self.sessions.len(),
            "files":stats.files,"failed":stats.failed,"input":input,"cached":cached,"output":output,"reasoning":reasoning,
            "estimated":estimated,"timed":timed,"turns":turns.len(),"index":stats,"elapsed_ms":elapsed_ms})
    }
}
