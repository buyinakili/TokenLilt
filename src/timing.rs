//! Match a request's first streaming event to the corresponding usage row.
//! Open Codex's log database read-only and never cache its log text.
use crate::session::key;
use rusqlite::{Connection, OpenFlags};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Debug)]
struct Sample {
    start: f64,
    first: f64,
    turn: Option<String>,
}

#[derive(Default)]
pub struct Timings {
    cursor: i64,
    db: Option<(PathBuf, Connection)>,
    groups: HashMap<String, Vec<Sample>>,
}

fn find_db(home: &Path) -> Option<PathBuf> {
    fs::read_dir(home)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name();
            let n = name
                .to_str()?
                .strip_prefix("logs_")?
                .strip_suffix(".sqlite")?
                .parse::<u32>()
                .ok()?;
            Some((n, e.path()))
        })
        .max()
        .map(|(_, p)| p)
}

impl Timings {
    pub fn update(&mut self, home: &Path) {
        let Some(path) = find_db(home) else { return };
        if self.poll(&path).is_err() {
            self.db = None;
        }
    }
    fn poll(&mut self, path: &Path) -> rusqlite::Result<()> {
        if self.db.as_ref().is_none_or(|(p, _)| p != path) {
            let db = Connection::open_with_flags(
                path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            db.busy_timeout(Duration::from_millis(80))?;
            db.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;")?;
            self.db = Some((path.to_owned(), db));
            self.cursor = 0;
            self.groups.clear();
        }
        let conn = &self.db.as_ref().unwrap().1;
        let last: i64 = conn.query_row("SELECT coalesce(max(id),0) FROM logs", [], |r| r.get(0))?;
        if last == self.cursor {
            return Ok(());
        }
        if last < self.cursor {
            self.groups.clear();
            self.cursor = 0;
        }
        let mut query=conn.prepare_cached("SELECT ts*1000 + ts_nanos/1000000.0, thread_id,
            target='feedback_tags', substr(feedback_log_body,instr(feedback_log_body,'turn.id=')+8,42)
            FROM logs WHERE id>? AND id<=? AND thread_id IS NOT NULL AND (
                (target='feedback_tags' AND instr(feedback_log_body,'transport=')>0)
                OR (target='codex_core::stream_events_utils' AND instr(feedback_log_body,'item_type=')>0))
            ORDER BY id")?;
        let mut rows = query.query([self.cursor.max(last - 90000), last])?;
        while let Some(row) = rows.next()? {
            let t: f64 = row.get(0)?;
            let id = key(row.get_ref(1)?.as_str()?);
            let group = self.groups.entry(id).or_default();
            if row.get::<_, bool>(2)? {
                let turn = row
                    .get_ref(3)?
                    .as_str()?
                    .as_bytes()
                    .windows(36)
                    .find(|v| v.iter().all(|b| b.is_ascii_hexdigit() || *b == b'-'))
                    .map(key);
                group.push(Sample {
                    start: t,
                    first: 0.,
                    turn,
                });
            } else if let Some(last) = group.last_mut()
                && last.first == 0.
            {
                last.first = t;
            }
        }
        for group in self.groups.values_mut() {
            if group.len() > 3500 {
                group.drain(..group.len() - 3500);
            }
        }
        self.cursor = last;
        Ok(())
    }
    pub fn measure(&self, id: &str, turn: &str, t: i64, prev: i64) -> (u64, u64) {
        let Some(group) = self.groups.get(id) else {
            return (0, 0);
        };
        let t = t as f64;
        let i = group.partition_point(|x| x.start <= t);
        if i > 0 {
            let s = &group[i - 1];
            if s.start > prev as f64
                && s.turn.as_deref().is_none_or(|v| turn == v)
                && s.start < s.first
                && s.first < t - 80.
                && t - s.start < 240000.
            {
                return (
                    (s.first - s.start).round() as u64,
                    (t - s.first).round() as u64,
                );
            }
        }
        (0, 0)
    }
}
