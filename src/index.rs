use crate::{
    cache::{Cache, Entry, Stamp},
    session::{Session, key},
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs::{self, File},
    io::{BufReader, Read, Seek, SeekFrom},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Mutex, mpsc},
    thread,
    time::Instant,
};

#[derive(Debug, Default, Clone, Serialize)]
pub struct Stats {
    pub files: usize,
    pub failed: usize,
    pub reused: usize,
    pub appended: usize,
    pub rebuilt: usize,
    pub removed: usize,
    pub source_bytes: u64,
    pub parsed_bytes: u64,
    pub checkpoint_bytes: u64,
    pub persistent: bool,
    pub cache_errors: usize,
    pub index_ms: u128,
}

pub struct Index {
    home: PathBuf,
    cache: Option<Cache>,
    files: HashMap<PathBuf, Entry>,
    order: Vec<PathBuf>,
    title_stamp: Option<Stamp>,
    pub titles: HashMap<String, String>,
    pub stats: Stats,
    started: bool,
}

fn stamp(m: &fs::Metadata) -> Stamp {
    Stamp {
        birth: m.creation_time(),
        modified: m.last_write_time(),
        length: m.len(),
    }
}

struct Source {
    path: PathBuf,
    key: String,
    stamp: Stamp,
    compressed: bool,
}

fn walk(dir: &Path, out: &mut Vec<Source>, failed: &mut usize) -> Result<()> {
    let contents = match fs::read_dir(dir) {
        Ok(files) => files,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    for ent in contents {
        let Ok(ent) = ent else {
            *failed += 1;
            continue;
        };
        let Ok(meta) = ent.metadata() else {
            *failed += 1;
            continue;
        };
        if meta.file_attributes() & 0x400 != 0 {
            continue;
        } // Skip reparse points and directory cycles.
        if meta.is_dir() {
            if ent.file_name() != ".tmp" && walk(&ent.path(), out, failed).is_err() {
                *failed += 1;
            }
        } else if meta.is_file() {
            let name = ent.file_name();
            let name = name.to_string_lossy();
            let compressed = name.ends_with(".jsonl.zst");
            if compressed || name.ends_with(".jsonl") {
                let path = ent.path();
                let k = key(path.as_os_str().as_encoded_bytes());
                out.push(Source {
                    path,
                    key: k,
                    stamp: stamp(&meta),
                    compressed,
                });
            }
        }
    }
    Ok(())
}

#[derive(Deserialize)]
struct Title {
    id: String,
    thread_name: String,
}

impl Index {
    pub fn new(home: PathBuf, cache_dir: &Path) -> Self {
        let home = fs::canonicalize(&home).unwrap_or(home);
        let namespace = key(home.as_os_str().as_encoded_bytes());
        let cache =
            Cache::open(&cache_dir.join(format!("usage-v2-{}.sqlite", &namespace[..16]))).ok();
        Self {
            home,
            cache,
            files: HashMap::new(),
            order: vec![],
            title_stamp: None,
            titles: HashMap::new(),
            stats: Stats::default(),
            started: false,
        }
    }
    pub fn sessions(&self) -> impl Iterator<Item = &Session> {
        self.order
            .iter()
            .filter_map(|p| self.files.get(p).map(|v| &v.session))
    }

    fn refresh_titles(&mut self) -> bool {
        let path = self.home.join("session_index.jsonl");
        let current = match fs::metadata(&path) {
            Ok(m) => Some(stamp(&m)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => return false,
        };
        if current == self.title_stamp {
            return false;
        }
        let mut next = HashMap::new();
        if current.is_some() {
            let Ok(data) = fs::read(&path) else {
                return false;
            };
            for line in data.split(|&b| b == b'\n') {
                if let Ok(title) = serde_json::from_slice::<Title>(line) {
                    let text: String = title
                        .thread_name
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                        .chars()
                        .take(180)
                        .collect();
                    next.insert(key(title.id), text);
                }
            }
        }
        self.titles = next;
        self.title_stamp = current;
        true
    }

    /// The UI can show a first partial result while cold history is decoded.
    pub fn scan(&mut self, mut progress: impl FnMut(&Self)) -> Result<bool> {
        let start = Instant::now();
        let mut sources = vec![];
        let previous_failures = self.stats.failed;
        self.stats = Stats {
            persistent: self.cache.is_some(),
            ..Stats::default()
        };
        for dir in ["sessions", "archived_sessions"] {
            walk(&self.home.join(dir), &mut sources, &mut self.stats.failed)?;
        }
        let plain: HashSet<_> = sources
            .iter()
            .filter(|s| !s.compressed)
            .map(|s| s.path.clone())
            .collect();
        sources.retain(|s| !s.compressed || !plain.contains(&s.path.with_extension("")));
        sources.sort_by(|a, b| {
            b.stamp
                .modified
                .cmp(&a.stamp.modified)
                .then_with(|| a.path.cmp(&b.path))
        });
        self.stats.files = sources.len();
        self.stats.source_bytes = sources.iter().map(|s| s.stamp.length).sum();
        let mut changed = self.refresh_titles() || !self.started;
        let present: HashSet<_> = sources.iter().map(|s| s.path.clone()).collect();
        let old_count = self.order.len();
        self.order.retain(|path| present.contains(path));
        self.files.retain(|path, _| present.contains(path));
        self.stats.removed = old_count - self.order.len();
        if self.stats.removed != 0 {
            changed = true;
        }
        if (!self.started || self.stats.removed > 0)
            && self.stats.failed == 0
            && let Some(cache) = &mut self.cache
        {
            let keys = sources.iter().map(|s| s.key.clone()).collect();
            if cache.prune(&keys).is_err() {
                self.stats.cache_errors += 1;
            }
        }
        // Reconcile membership in the same order as a restart. A rollout moving
        // between active and archived folders can temporarily exist in both.
        // Do not reshuffle session slots on every ordinary append.
        if self.order.len() != sources.len() || self.stats.removed > 0 {
            self.order = sources.iter().map(|s| s.path.clone()).collect();
        }
        let mut work = VecDeque::new();
        for src in sources {
            if self
                .files
                .get(&src.path)
                .is_some_and(|e| e.stamp == src.stamp)
            {
                self.stats.reused += 1;
                continue;
            }
            let previous = self.files.remove(&src.path).or_else(|| {
                self.cache
                    .as_ref()
                    .and_then(|cache| match cache.load(&src.key) {
                        Ok(entry) => entry,
                        Err(_) => {
                            self.stats.cache_errors += 1;
                            None
                        }
                    })
            });
            match previous {
                Some(entry) if entry.stamp == src.stamp => {
                    self.files.insert(src.path, entry);
                    self.stats.reused += 1;
                    changed = true;
                }
                previous => work.push_back((src, previous)),
            }
        }

        if !work.is_empty() {
            changed = true;
            let cold = !self.started && work.len() > 1;
            let mut sent = false;
            let workers = if cold {
                thread::available_parallelism()
                    .map_or(2, usize::from)
                    .clamp(1, 3)
                    .min(work.len())
            } else {
                1
            };
            let mut accept = |src: Source, result: Result<Change>| {
                let Ok(change) = result else {
                    self.stats.failed += 1;
                    return;
                };
                self.stats.parsed_bytes += change.bytes;
                self.stats.checkpoint_bytes += change.verified;
                if change.appended {
                    self.stats.appended += 1;
                } else {
                    self.stats.rebuilt += 1;
                }
                if let Some(cache) = &mut self.cache
                    && cache.save(&src.key, &change.entry, change.start).is_err()
                {
                    self.stats.cache_errors += 1;
                }
                self.files.insert(src.path, change.entry);
                // A warm rebuild normally finishes before WebView2 starts. Skip
                // sending all cached rows twice while a few appends are pending.
                if cold
                    && !sent
                    && self.stats.reused == 0
                    && self
                        .sessions()
                        .any(|s| !s.state.quotas.is_empty() || !s.calls.is_empty())
                {
                    progress(self);
                    sent = true;
                }
            };
            if workers == 1 {
                for (src, entry) in work {
                    let result = read(&src, entry);
                    accept(src, result);
                }
            } else {
                let queue = Mutex::new(work);
                let (send, receive) = mpsc::sync_channel(workers);
                thread::scope(|scope| {
                    for _ in 0..workers {
                        let queue = &queue;
                        let send = send.clone();
                        scope.spawn(move || {
                            while let Some((src, entry)) = {
                                let mut tasks = queue.lock().unwrap();
                                tasks.pop_front()
                            } {
                                let result = read(&src, entry);
                                if send.send((src, result)).is_err() {
                                    break;
                                }
                            }
                        });
                    }
                    drop(send);
                    for (src, result) in receive {
                        accept(src, result);
                    }
                });
            }
        }
        self.stats.index_ms = start.elapsed().as_millis();
        self.started = true;
        Ok(changed || self.stats.failed != previous_failures)
    }
}

struct Change {
    entry: Entry,
    start: usize,
    appended: bool,
    bytes: u64,
    verified: u64,
}

// A file can be replaced, truncated and grown past the last offset between polls.
// Compare small samples at both ends of the old prefix before trusting a resume.
fn checkpoint(file: &mut File, end: u64, verified: &mut u64) -> Result<String> {
    let mut sample = [0u8; 8192];
    let head = end.min(4096) as usize;
    let tail = (end - head as u64).min(4096) as usize;
    file.rewind()?;
    file.read_exact(&mut sample[..head])?;
    if tail != 0 {
        file.seek(SeekFrom::Start(end - tail as u64))?;
        file.read_exact(&mut sample[head..head + tail])?;
    }
    *verified += (head + tail) as u64;
    Ok(key(&sample[..head + tail]))
}

fn read(src: &Source, old: Option<Entry>) -> Result<Change> {
    let mut file = File::open(&src.path)?;
    let current = stamp(&file.metadata()?);
    ensure!(
        current.birth == src.stamp.birth && current.length >= src.stamp.length,
        "Log changed during scan"
    );
    let mut verified = 0;
    let mut resume = None;
    if !src.compressed
        && let Some(prev) = old
        && prev.stamp.birth == src.stamp.birth
        && prev.stamp.length < src.stamp.length
        && prev.pos > 0
        && prev.boundary == checkpoint(&mut file, prev.pos, &mut verified)?
    {
        resume = Some(prev);
    }
    let appended = resume.is_some();
    let (mut session, offset) = resume
        .map(|v| (v.session, v.pos))
        .unwrap_or_else(|| (Session::new(&src.path), 0));
    let exact = session.state.exact;
    let old_len = session.calls.len();
    file.seek(SeekFrom::Start(offset))?;
    let bytes = src.stamp.length - offset;
    let input = (&mut file).take(bytes);
    let pos = if src.compressed {
        let z = zstd::stream::read::Decoder::new(input)?;
        session.read_stream(BufReader::with_capacity(256 * 1024, z))?;
        src.stamp.length
    } else {
        offset + session.read_stream(BufReader::with_capacity(256 * 1024, input))?
    };
    ensure!(file.stream_position()? == src.stamp.length, "Short read");
    let start = if session.state.exact != exact {
        0
    } else {
        old_len
    };
    let boundary = if src.compressed {
        String::new()
    } else {
        checkpoint(&mut file, pos, &mut verified)?
    };
    let end = stamp(&file.metadata()?);
    ensure!(
        end.birth == src.stamp.birth && (end == src.stamp || end.length > src.stamp.length),
        "Log changed during read"
    );
    Ok(Change {
        entry: Entry {
            stamp: src.stamp,
            session,
            pos,
            boundary,
        },
        start,
        bytes,
        verified,
        appended,
    })
}
