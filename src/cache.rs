//! File positions, parser state and append-only batches are committed together.
//! This DB is a disposable cache. The original rollout files are always read-only.
use crate::session::{Call, Session, State, key};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path, time::Duration};

#[derive(Debug, Copy, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stamp {
    pub birth: u64,
    pub modified: u64,
    pub length: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Header {
    pub stamp: Stamp,
    /// Offset of the first incomplete JSONL record, or the entire compressed length.
    pub pos: u64,
    pub boundary: String,
    state: State,
    count: usize,
}

#[derive(Debug)]
pub struct Entry {
    pub stamp: Stamp,
    pub pos: u64,
    pub boundary: String,
    pub session: Session,
}

const APP_ID: i64 = 0x544c5432;
const SCHEMA: i64 = 1;

pub struct Cache {
    db: Connection,
}
impl Cache {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        match Self::connect(path) {
            Ok(c) => Ok(c),
            Err(e) => {
                let corrupt = matches!(
                    e.downcast_ref::<rusqlite::Error>()
                        .and_then(|e| e.sqlite_error_code()),
                    Some(rusqlite::ErrorCode::NotADatabase | rusqlite::ErrorCode::DatabaseCorrupt)
                );
                if !corrupt {
                    return Err(e);
                }
                // Keep the damaged file for recovery. Never move a locked database.
                let backup = path.with_extension(format!("damaged-{}", std::process::id()));
                if backup.exists() {
                    return Err(e);
                }
                fs::rename(path, &backup)?;
                Self::connect(path)
            }
        }
    }
    fn connect(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.busy_timeout(Duration::from_millis(300))?;
        db.execute_batch(
            "PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON; PRAGMA temp_store=MEMORY;",
        )?;
        let app: i64 = db.query_row("PRAGMA application_id", [], |r| r.get(0))?;
        let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if app == 0 && version == 0 {
            let empty: bool =
                db.query_row("SELECT NOT EXISTS(SELECT 1 FROM sqlite_schema)", [], |r| {
                    r.get(0)
                })?;
            ensure!(empty, "Unrecognized index");
            db.execute_batch(&format!("BEGIN IMMEDIATE;
                PRAGMA application_id={APP_ID}; PRAGMA user_version={SCHEMA};
                CREATE TABLE files(k TEXT PRIMARY KEY, meta BLOB NOT NULL, checksum TEXT NOT NULL) WITHOUT ROWID;
                CREATE TABLE batches(k TEXT NOT NULL REFERENCES files(k) ON DELETE CASCADE,
                    start INTEGER NOT NULL, rows BLOB NOT NULL, checksum TEXT NOT NULL,
                    PRIMARY KEY(k,start)) WITHOUT ROWID;
                COMMIT;"))?;
        } else {
            ensure!(app == APP_ID && version == SCHEMA, "Unknown index version");
        }
        Ok(Self { db })
    }

    pub fn load(&self, k: &str) -> Result<Option<Entry>> {
        let mut stmt = self
            .db
            .prepare_cached("SELECT meta,checksum FROM files WHERE k=?")?;
        let Some((bytes, sum)) = stmt
            .query_row([k], |r| {
                Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, String>(1)?))
            })
            .optional()?
        else {
            return Ok(None);
        };
        ensure!(key(&bytes) == sum, "Invalid index metadata");
        let h: Header = serde_json::from_slice(&bytes)?;
        ensure!(h.pos <= h.stamp.length, "Invalid index offset");
        let mut stmt = self
            .db
            .prepare_cached("SELECT start,rows,checksum FROM batches WHERE k=? ORDER BY start")?;
        let mut batches = stmt.query([k])?;
        let mut calls = Vec::with_capacity(h.count.min(32768));
        while let Some(row) = batches.next()? {
            let value = row.get_ref(1)?.as_blob()?;
            ensure!(
                row.get::<_, usize>(0)? == calls.len() && key(value) == row.get_ref(2)?.as_str()?,
                "Broken index batch"
            );
            calls.extend(serde_json::from_slice::<Vec<Call>>(value)?);
        }
        ensure!(calls.len() == h.count, "Incomplete index");
        Ok(Some(Entry {
            stamp: h.stamp,
            pos: h.pos,
            boundary: h.boundary,
            session: Session {
                state: h.state,
                calls,
            },
        }))
    }

    pub fn save(&mut self, k: &str, e: &Entry, start: usize) -> Result<()> {
        let meta = serde_json::to_vec(&Header {
            stamp: e.stamp,
            pos: e.pos,
            boundary: e.boundary.clone(),
            state: e.session.state.clone(),
            count: e.session.calls.len(),
        })?;
        let tx = self.db.transaction()?;
        if start == 0 {
            tx.execute("DELETE FROM files WHERE k=?", [k])?;
        }
        tx.execute(
            "INSERT INTO files(k,meta,checksum) VALUES (?,?,?)
                    ON CONFLICT(k) DO UPDATE SET meta=excluded.meta, checksum=excluded.checksum",
            params![k, &meta, key(&meta)],
        )?;
        if start < e.session.calls.len() {
            let data = serde_json::to_vec(&e.session.calls[start..])?;
            tx.execute(
                "INSERT INTO batches(k,start,rows,checksum) VALUES (?,?,?,?)",
                params![k, start, &data, key(&data)],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn prune(&mut self, live: &std::collections::HashSet<String>) -> Result<()> {
        let mut query = self.db.prepare("SELECT k FROM files")?;
        let obsolete = query
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(query);
        let tx = self.db.transaction()?;
        for k in obsolete {
            if !live.contains(&k) {
                tx.execute("DELETE FROM files WHERE k=?", [&k])?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}
