use serde_json::{Value, json};
use std::{fs, io::Write, path::PathBuf};
use tempfile::TempDir;
use tokenlilt::{
    index::Index,
    report::{Reporter, Snapshot},
};

struct Fixture {
    root: TempDir,
    file: PathBuf,
    home: PathBuf,
    cache: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("codex");
        let cache = root.path().join("cache");
        fs::create_dir_all(home.join("sessions")).unwrap();
        let file = home.join("sessions/test.jsonl");
        Self {
            root,
            file,
            home,
            cache,
        }
    }
    fn index(&self) -> Index {
        Index::new(self.home.clone(), &self.cache)
    }
    fn append(&self, text: &str) {
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.file)
            .unwrap();
        f.write_all(text.as_bytes()).unwrap();
    }
    fn db(&self) -> PathBuf {
        fs::read_dir(&self.cache)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|v| v == "sqlite"))
            .unwrap()
    }
}
fn scan(idx: &mut Index) -> Snapshot {
    idx.scan(|_| {}).unwrap();
    assert!(idx.stats.persistent);
    Reporter::default().snapshot(idx, false)
}
fn event(kind: &str, t: i64, body: Value) -> String {
    let time = chrono::DateTime::from_timestamp(1800000000 + t, 0)
        .unwrap()
        .to_rfc3339();
    format!("{}\n", json!({"timestamp":time,"type":kind,"payload":body}))
}
fn exact(t: i64) -> String {
    event(
        "token_usage_record",
        t,
        json!({"response_id":format!("secret-response-{t}"),"usage":{
            "input_tokens":100+t,"cached_input_tokens":25,"output_tokens":10,"reasoning_output_tokens":4
        }}),
    )
}
fn legacy(t: i64) -> String {
    event(
        "event_msg",
        t,
        json!({"type":"token_count","info":{"model_context_window":16384,
            "last_token_usage":{"input_tokens":30,"output_tokens":2},
            "total_token_usage":{"total_tokens":20+t}
        }}),
    )
}
fn limits(t: i64, reset: i64, used: i64, plan: &str, dual: bool) -> String {
    let mut rate = json!({"limit_id":"codex","plan_type":plan,"primary":{
        "window_minutes":10080,"used_percent":used,"resets_at":1800000000+reset}});
    if dual {
        rate["secondary"] = json!({"window_minutes":300,"used_percent":28,"resets_at":1800003600});
    }
    event(
        "event_msg",
        t,
        json!({"type":"token_count","rate_limits":rate}),
    )
}

#[test]
fn restart_append_partial_utf8_and_unterminated_row() {
    let f = Fixture::new();
    f.append(&exact(1));
    let mut index = f.index();
    let original = scan(&mut index);
    assert_eq!(index.stats.rebuilt, 1);
    assert_eq!(original.rows.len(), 1);
    assert!(!index.scan(|_| {}).unwrap());
    assert_eq!(index.stats.parsed_bytes, 0);
    drop(index);
    let mut index = f.index();
    assert_eq!(original, scan(&mut index));
    assert_eq!(index.stats.reused, 1);
    assert_eq!(index.stats.parsed_bytes, 0);
    let complete = event(
        "token_usage_record",
        2,
        json!({"response_id":"第二条","usage":{"input_tokens":2}}),
    );
    let b = complete.as_bytes();
    let split = complete.find('第').unwrap() + 1;
    fs::OpenOptions::new()
        .append(true)
        .open(&f.file)
        .unwrap()
        .write_all(&b[..split])
        .unwrap();
    assert_eq!(scan(&mut index), original);
    drop(index);
    let mut index = f.index();
    fs::OpenOptions::new()
        .append(true)
        .open(&f.file)
        .unwrap()
        .write_all(&b[split..b.len() - 1])
        .unwrap();
    assert_eq!(scan(&mut index).rows.len(), 2);
    assert_eq!(index.stats.appended, 1);
    assert_eq!(index.stats.parsed_bytes, b.len() as u64 - 1);
    f.append(&format!("\n{}", exact(3)));
    assert_eq!(scan(&mut index).rows.len(), 3);
    assert_eq!(scan(&mut f.index()).rows.len(), 3);
    assert_eq!(index.stats.cache_errors, 0);
}

#[test]
fn real_records_replace_legacy_estimates_and_never_double_count() {
    let f = Fixture::new();
    f.append(&legacy(0));
    f.append(&legacy(0));
    f.append(&legacy(1));
    let old = scan(&mut f.index());
    assert_eq!(old.rows.len(), 2);
    assert_eq!(old.rows[0].14, 1);
    assert!(!old.rows[0].15);
    assert_eq!(old.sessions[0].2, 16384);
    f.append(&exact(2));
    f.append(&legacy(2));
    f.append(&exact(2));
    let report = scan(&mut f.index());
    assert_eq!(report.rows.len(), 1);
    assert_eq!(report.rows[0].14, 0);
    assert_eq!(report.rows[0].3, 1);
    assert_eq!(report, scan(&mut f.index()));
}

#[test]
fn replacement_even_when_larger_truncation_and_deletion() {
    let f = Fixture::new();
    f.append(&exact(1));
    let mut index = f.index();
    scan(&mut index);
    fs::write(&f.file, format!("{}{}", exact(2), exact(3))).unwrap();
    let changed = scan(&mut index);
    assert_eq!(changed.rows.len(), 2);
    assert_eq!(changed.rows[1].5, 102);
    assert_eq!(index.stats.rebuilt, 1);
    fs::write(&f.file, exact(4)).unwrap();
    assert_eq!(scan(&mut index).rows[0].5, 104);
    assert_eq!(index.stats.rebuilt, 1);
    fs::remove_file(&f.file).unwrap();
    assert!(scan(&mut index).rows.is_empty());
    assert_eq!(index.stats.removed, 1);
    let db = rusqlite::Connection::open(f.db()).unwrap();
    for table in ["files", "batches"] {
        let n = db
            .query_row(&format!("select count(*) from {table}"), [], |r| {
                r.get::<_, u32>(0)
            })
            .unwrap();
        assert_eq!(n, 0);
    }
}

#[test]
fn zstd_archive_migration_stable_filter_and_deduplication() {
    let f = Fixture::new();
    f.append(&exact(1));
    let z = f.file.with_extension("jsonl.zst");
    let compress = |s: &str| zstd::encode_all(s.as_bytes(), 1).unwrap();
    fs::write(&z, compress(&exact(2))).unwrap();
    let mut index = f.index();
    let first = scan(&mut index);
    assert_eq!(first.rows[0].5, 101);
    assert_eq!(index.stats.files, 1);
    fs::remove_file(&f.file).unwrap();
    let archived = f.home.join("archived_sessions");
    fs::create_dir_all(&archived).unwrap();
    let new = archived.join("test.jsonl.zst");
    fs::rename(z, &new).unwrap();
    let moved = scan(&mut index);
    assert_eq!(moved.sessions[0].4, first.sessions[0].4);
    assert_eq!(moved.rows[0].5, 102);
    fs::write(&new, compress(&format!("{}{}", exact(3), exact(4)))).unwrap();
    f.append(&exact(4));
    let final_report = scan(&mut index);
    assert_eq!(final_report.rows.len(), 2);
    assert_eq!(final_report, scan(&mut f.index()));
}

#[test]
fn quotas_keep_a_single_snapshot_tolerate_rounding_and_recover() {
    let f = Fixture::new();
    f.append(&limits(0, 500000, 2, "plus", true));
    f.append(&limits(30, 400000, 71, "plus", false));
    let mut index = f.index();
    let report = scan(&mut index);
    let q = report.quota.unwrap();
    assert_eq!(q.week.unwrap().0, 98.);
    assert_eq!(q.short.unwrap().0, 72.);
    f.append(&limits(31, 499999, 3, "plus", false));
    let q = scan(&mut index).quota.unwrap();
    assert_eq!(q.week.unwrap().0, 97.);
    assert_eq!(q.short, None);
    f.append(&limits(32, 700000, 4, "plus", false));
    assert_eq!(scan(&mut index).quota.unwrap().week.unwrap().0, 97.);
    f.append(&limits(932, 400000, 71, "plus", false));
    assert_eq!(scan(&mut f.index()).quota.unwrap().week.unwrap().0, 29.);
    f.append(&limits(933, 300000, 80, "pro", false));
    assert_eq!(scan(&mut index).quota.unwrap().week.unwrap().0, 20.);
    fs::write(f.home.join("sessions/api.jsonl"), exact(950)).unwrap();
    assert!(scan(&mut index).quota.is_none());
}

#[test]
fn index_contains_only_derived_fields_and_title_changes_need_no_reparse() {
    let f = Fixture::new();
    f.append(&event(
        "session_meta",
        1,
        json!({"id":"sensitive-session-123456","cwd":"D:/private-path/Example",
        "instructions":"sensitive-instructions"}),
    ));
    f.append(&event(
        "response_item",
        1,
        json!({"type":"message","text":"sensitive-prompt"}),
    ));
    f.append(&event(
        "turn_context",
        1,
        json!({"turn_id":"sensitive-turn","model":"demo","effort":"high"}),
    ));
    f.append(&exact(3));
    let titles = f.home.join("session_index.jsonl");
    fs::write(
        &titles,
        json!({"id":"sensitive-session-123456","thread_name":"sensitive-title"}).to_string(),
    )
    .unwrap();
    let mut index = f.index();
    let first = scan(&mut index);
    assert_eq!(first.sessions[0].0, "Example");
    assert_eq!(first.sessions[0].1, "123456");
    assert_eq!(first.sessions[0].3, "sensitive-title");
    assert_eq!(first.rows[0].12, "high");
    let bytes = fs::read(f.db()).unwrap();
    for secret in ["sensitive-", "secret-response-", "private-path"] {
        assert!(!bytes.windows(secret.len()).any(|w| w == secret.as_bytes()));
    }
    fs::write(
        titles,
        json!({"id":"sensitive-session-123456","thread_name":"新标题"}).to_string(),
    )
    .unwrap();
    assert_eq!(scan(&mut index).sessions[0].3, "新标题");
    assert_eq!(index.stats.parsed_bytes, 0);
}

#[test]
fn corrupt_cache_rebuilds_and_unwritable_cache_falls_back() {
    let f = Fixture::new();
    f.append(&exact(9));
    let original = scan(&mut f.index());
    let db = f.db();
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute("UPDATE batches SET rows=X'00'", []).unwrap();
    drop(conn);
    let mut repaired = f.index();
    assert_eq!(scan(&mut repaired), original);
    assert_eq!(repaired.stats.cache_errors, 1);
    drop(repaired);
    fs::write(&db, b"broken disposable index").unwrap();
    assert_eq!(scan(&mut f.index()), original);
    let path = f.root.path().join("not-a-folder");
    fs::write(&path, b"keep").unwrap();
    let mut fallback = Index::new(f.home.clone(), &path);
    fallback.scan(|_| {}).unwrap();
    assert!(!fallback.stats.persistent);
    assert_eq!(Reporter::default().snapshot(&fallback, false), original);
    assert_eq!(fs::read(path).unwrap(), b"keep");
}

#[test]
fn delta_transmits_only_new_and_revised_rows() {
    let f = Fixture::new();
    f.append(&exact(1));
    f.append(&exact(2));
    let mut index = f.index();
    let mut reporter = Reporter::default();
    index.scan(|_| {}).unwrap();
    let old = reporter.snapshot(&index, false);
    f.append(&exact(3));
    index.scan(|_| {}).unwrap();
    let current = reporter.snapshot(&index, false);
    let patch: Value = serde_json::from_str(&current.message(Some(&old), 2).unwrap()).unwrap();
    assert_eq!(patch["base"], 1);
    assert_eq!(patch["remove"], 0);
    assert_eq!(patch["start"], 0);
    assert_eq!(patch["rows"].as_array().unwrap().len(), 1);
    let full: Value = serde_json::from_str(&current.message(None, 3).unwrap()).unwrap();
    assert!(full["base"].is_null());
    assert_eq!(full["rows"].as_array().unwrap().len(), 3);
}
#[test]
fn large_tool_results_do_not_change_offsets_or_count_as_usage() {
    let f = Fixture::new();
    let long = format!(
        r#"{{"timestamp":"2026-10-10T12:00:00Z","type":"response_item","payload":{{"type":"message","text":"{}"}}}}"#,
        "A".repeat(3_000_000)
    );
    let prefix = exact(0);
    f.append(&prefix);
    f.append(&long);
    let mut index = f.index();
    assert_eq!(scan(&mut index).rows.len(), 1);
    f.append(&format!("\n{}", exact(1)));
    let report = scan(&mut index);
    assert_eq!(report.rows.len(), 2);
    f.append(&exact(2));
    assert_eq!(scan(&mut index).rows.len(), 3);
    assert_eq!(index.stats.parsed_bytes, exact(2).len() as u64);
    assert_eq!(index.stats.appended, 1);
}
#[test]
fn read_only_timing_match_and_completed_turn() {
    let f = Fixture::new();
    let id = "sample-session";
    let turn = "12345678-1234-5678-1234-123456789abc";
    f.append(&event("session_meta", 0, json!({"id":id,"cwd":"C:/demo"})));
    f.append(&event(
        "turn_context",
        0,
        json!({"turn_id":turn,"model":"demo"}),
    ));
    f.append(&exact(2));
    f.append(&event(
        "event_msg",
        3,
        json!({"type":"task_complete","turn_id":turn,"time_to_first_token_ms":450}),
    ));
    let db = rusqlite::Connection::open(f.home.join("logs_3.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE logs(id INTEGER PRIMARY KEY,ts INTEGER,ts_nanos INTEGER,thread_id TEXT,target TEXT,feedback_log_body TEXT);").unwrap();
    db.execute(
        "INSERT INTO logs VALUES(1,1800000000,100000000,?,'feedback_tags',?)",
        [id, &format!("transport=ws turn.id={turn}")],
    )
    .unwrap();
    db.execute("INSERT INTO logs VALUES(2,1800000000,420000000,?,'codex_core::stream_events_utils','item_type=message')",[id]).unwrap();
    let mut index = f.index();
    scan(&mut index);
    let mut report = Reporter::default();
    report.timings.update(&f.home);
    let a = report.snapshot(&index, false);
    assert_eq!((a.rows[0].9, a.rows[0].10, a.rows[0].11), (320, 1580, 450));
    assert_eq!(db.total_changes(), 2);
    report.timings.update(&f.home);
    assert_eq!(report.snapshot(&index, false), a);
}
#[test]
fn split_json_after_inner_brace_is_retried_on_restart() {
    let f = Fixture::new();
    let line = exact(7);
    let end = line.find('}').unwrap() + 1;
    f.append(&line[..end]);
    assert!(scan(&mut f.index()).rows.is_empty());
    f.append(&line[end..]);
    assert_eq!(scan(&mut f.index()).rows[0].5, 107);
}
#[test]
fn same_size_change_and_other_codex_home_never_reuse_old_rows() {
    let f = Fixture::new();
    f.append(&exact(1));
    let mut idx = f.index();
    scan(&mut idx);
    fs::write(&f.file, exact(9)).unwrap();
    let file = fs::File::options().write(true).open(&f.file).unwrap();
    file.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(1))
        .unwrap();
    drop(file);
    let report = scan(&mut idx);
    assert_eq!(report.rows[0].5, 109);
    let second = Fixture::new();
    let mut other = Index::new(second.home.clone(), &f.cache);
    assert!(scan(&mut other).rows.is_empty());
    assert_eq!(scan(&mut f.index()), report);
}
