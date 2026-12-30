//! Parse only the usage fields we need. No raw lines, prompts or responses enter the index.
use crate::limits::{self, Candidate, Limits};
use chrono::DateTime;
use memchr::{memchr, memmem};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{self, BufRead};
use std::path::Path;

pub fn key(bytes: impl AsRef<[u8]>) -> String {
    let hash = Sha256::digest(bytes);
    let mut result = String::with_capacity(32);
    const HEX: &[u8] = b"0123456789abcdef";
    for &b in &hash[..16] {
        result.push(HEX[(b >> 4) as usize] as char);
        result.push(HEX[(b & 15) as usize] as char);
    }
    result
}

fn tail(s: &str, len: usize) -> String {
    s.chars()
        .skip(s.chars().count().saturating_sub(len))
        .collect()
}

#[derive(Debug, Default, Serialize, Deserialize, Clone)]
pub struct State {
    pub id: String,
    pub suffix: String,
    pub project: String,
    pub view_key: String,
    pub context: u64,
    pub exact: bool,
    pub first: BTreeMap<String, u64>,
    pub quotas: Vec<Candidate>,
    turn: Option<String>,
    model: Option<String>,
    effort: String,
    total: u64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Call {
    pub t: i64,
    pub id: String,
    pub turn: String,
    pub model: String,
    pub effort: String,
    pub input: u64,
    pub cached: u64,
    pub output: u64,
    pub reasoning: u64,
    pub written: u64,
    pub known: bool,
}

#[derive(Debug, Default)]
pub struct Session {
    pub state: State,
    pub calls: Vec<Call>,
}

#[derive(Deserialize)]
struct Event {
    timestamp: Option<String>,
    #[serde(rename = "type")]
    kind: String,
    payload: Payload,
}

#[derive(Deserialize)]
struct Payload {
    #[serde(rename = "type")]
    kind: Option<String>,
    id: Option<String>,
    cwd: Option<String>,
    turn_id: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    time_to_first_token_ms: Option<u64>,
    rate_limits: Option<Limits>,
    info: Option<Info>,
    usage: Option<Usage>,
    response_id: Option<String>,
}
#[derive(Deserialize)]
struct Info {
    model_context_window: Option<u64>,
    total_token_usage: Option<Usage>,
    last_token_usage: Option<Usage>,
}
#[derive(Deserialize)]
struct Usage {
    total_tokens: Option<u64>,
    input_tokens: Option<u64>,
    cached_input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    reasoning_output_tokens: Option<u64>,
    cache_write_input_tokens: Option<u64>,
}

impl Session {
    pub fn new(path: &Path) -> Self {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let base = file.strip_suffix(".zst").unwrap_or(&file);
        let mut state = State {
            project: "未命名".to_owned(),
            view_key: key(base)[..24].to_owned(),
            ..State::default()
        };
        state.identify(&tail(&file, 42));
        Self {
            state,
            calls: vec![],
        }
    }

    fn ingest(&mut self, e: Event) {
        let p = e.payload;
        let s = &mut self.state;
        match e.kind.as_str() {
            "session_meta" => {
                if let Some(id) = p.id.filter(|v| !v.is_empty()) {
                    s.identify(&id);
                }
                s.project = p
                    .cwd
                    .as_deref()
                    .and_then(|v| v.rsplit(['\\', '/']).find(|v| !v.is_empty()))
                    .unwrap_or("未命名")
                    .to_owned();
                return;
            }
            "turn_context" => {
                s.turn = p.turn_id.map(key);
                s.model = p.model;
                s.effort = p.effort.unwrap_or_default();
                return;
            }
            "event_msg" => match p.kind.as_deref() {
                Some("task_started") => {
                    s.turn = p.turn_id.map(key);
                    return;
                }
                Some("task_complete") => {
                    if let (Some(turn), Some(ms)) = (p.turn_id, p.time_to_first_token_ms) {
                        s.first.insert(key(turn), ms);
                    }
                    return;
                }
                Some("token_count") => {}
                _ => return,
            },
            "token_usage_record" => {}
            _ => return,
        }
        let Some(t) = e
            .timestamp
            .as_deref()
            .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
            .map(|t| t.timestamp_millis())
        else {
            return;
        };
        let exact = e.kind == "token_usage_record";
        let usage = if exact {
            p.usage
        } else {
            if let Some(limits) = p.rate_limits {
                limits::record(&mut s.quotas, limits, t);
            }
            let Some(info) = p.info else { return };
            if let Some(ctx) = info.model_context_window.filter(|&n| n > 0) {
                s.context = ctx;
            }
            let total = info
                .total_token_usage
                .and_then(|u| u.total_tokens)
                .unwrap_or_default();
            if s.exact || total == 0 || total == s.total {
                return;
            }
            s.total = total;
            info.last_token_usage
        };
        let Some(u) = usage else {
            return;
        };
        let input = u.input_tokens.unwrap_or_default();
        let output = u.output_tokens.unwrap_or_default();
        if input == 0 && output == 0 {
            return;
        }
        if exact && !s.exact {
            self.calls.clear();
            s.exact = true;
        }
        let turn = p
            .turn_id
            .filter(|v| !v.is_empty())
            .map(key)
            .or_else(|| s.turn.clone())
            .unwrap_or_else(|| key(t.to_string()));
        let id = p
            .response_id
            .filter(|v| !v.is_empty())
            .map(key)
            .unwrap_or_else(|| {
                let serial = if exact {
                    t.to_string()
                } else {
                    s.total.to_string()
                };
                key(format!("{}:{turn}:{serial}", s.id))
            });
        self.calls.push(Call {
            t,
            id,
            turn,
            model: p
                .model
                .filter(|v| !v.is_empty())
                .or_else(|| s.model.clone())
                .unwrap_or_else(|| "未知".to_owned()),
            effort: s.effort.clone(),
            input,
            output,
            cached: u.cached_input_tokens.unwrap_or_default().min(input),
            reasoning: u.reasoning_output_tokens.unwrap_or_default().min(output),
            written: u.cache_write_input_tokens.unwrap_or_default(),
            known: u.cached_input_tokens.is_some(),
        });
    }

    // Consume complete records only. A writer may be halfway through a UTF-8 sequence,
    // even after a closing brace from a nested object. Re-read an incomplete tail.
    pub fn read_stream(&mut self, mut input: impl BufRead) -> io::Result<u64> {
        let mut pos = 0;
        let mut buffer = Vec::new();
        let mut skipped = 0;
        loop {
            let block = input.fill_buf()?;
            if block.is_empty() {
                // A skipped response is unrelated to usage, including when its
                // final line was still being written at the time of this scan.
                if skipped != 0 {
                    return Ok(pos);
                }
                if !buffer.is_empty()
                    && let Ok(e) = serde_json::from_slice::<Event>(&buffer)
                {
                    self.ingest(e);
                    pos += buffer.len() as u64;
                } else if !buffer.is_empty()
                    && serde_json::from_slice::<serde::de::IgnoredAny>(&buffer).is_ok()
                {
                    pos += buffer.len() as u64;
                }
                return Ok(pos);
            }
            if let Some(end) = memchr(b'\n', block) {
                if skipped != 0 {
                    pos += skipped + end as u64 + 1;
                    skipped = 0;
                    input.consume(end + 1);
                    continue;
                }
                let line = if buffer.is_empty() {
                    &block[..end]
                } else {
                    buffer.extend_from_slice(&block[..end]);
                    &buffer
                };
                if relevant(line)
                    && let Ok(e) = serde_json::from_slice(line)
                {
                    self.ingest(e);
                }
                pos += line.len() as u64 + 1;
                buffer.clear();
                input.consume(end + 1);
            } else {
                if skipped != 0 {
                    skipped += block.len() as u64;
                } else if buffer.is_empty() && is_response(block) {
                    // Avoid allocating a line-sized buffer for large tool outputs and images.
                    skipped = block.len() as u64;
                } else {
                    buffer.extend_from_slice(block);
                    if is_response(&buffer) {
                        skipped = buffer.len() as u64;
                        buffer.clear();
                    }
                }
                let n = block.len();
                input.consume(n);
            }
        }
    }
}

fn is_response(line: &[u8]) -> bool {
    // Canonical rollout rows list their top-level type before the payload. This
    // common path skips large images and tool results without interpreting them.
    if line.starts_with(b"{\"timestamp\":\"") {
        let end = line.len().min(128);
        let head = &line[..end];
        let marker = b"\",\"type\":\"";
        if let Some(i) = memmem::find(head, marker) {
            return head[i + marker.len()..].starts_with(b"response_item\"");
        }
    }
    false
}

fn relevant(line: &[u8]) -> bool {
    if is_response(line) {
        return false;
    }
    [
        b"\"token_usage_record\"".as_slice(),
        b"\"token_count\"",
        b"\"session_meta\"",
        b"\"turn_context\"",
        b"\"task_complete\"",
        b"\"task_started\"",
    ]
    .iter()
    .any(|pattern| memmem::find(line, pattern).is_some())
}

impl State {
    fn identify(&mut self, id: &str) {
        self.id = key(id);
        self.suffix = tail(id, 6);
    }
}
