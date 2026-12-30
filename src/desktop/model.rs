//! Usage, price and calendar rules shared by the native pill and expanded panel.
use super::render::Display;
use chrono::{DateTime, Datelike, Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};
use tokenlilt::report::{Row, Snapshot};
pub const DAY: i64 = 86_400_000;
pub const PAGE: usize = 12;
pub const DEFAULTS: [(&str, [f64; 3]); 6] = [
    ("gpt-6.3-astra", [8., 0.4, 40.]),
    ("gpt-6.2-astra", [8., 0.4, 40.]),
    ("gpt-6.2-sol", [2., 0.1, 10.]),
    ("gpt-6.1-terra", [1., 0.05, 5.]),
    ("gpt-6.1-sol", [2., 0.1, 10.]),
    ("gpt-5.6-sol", [5., 0.5, 30.]),
];
pub const DISPLAY: [(&str, &str); 4] = [
    ("auto", "自动 · 可用额度"),
    ("short", "5 小时剩余"),
    ("tokens", "今日 Token"),
    ("week", "周剩余额度"),
];
pub fn now() -> i64 {
    Local::now().timestamp_millis()
}
pub fn date(t: i64) -> DateTime<Local> {
    Local
        .timestamp_millis_opt(t)
        .single()
        .unwrap_or_else(Local::now)
}
pub fn midnight(day: NaiveDate) -> i64 {
    let t = day.and_hms_opt(0, 0, 0).unwrap();
    Local
        .from_local_datetime(&t)
        .earliest()
        .map(|x| x.timestamp_millis())
        .unwrap_or_else(|| t.and_utc().timestamp_millis())
}
pub fn stamp(t: i64) -> String {
    date(t).format("%m-%d %H:%M:%S").to_string()
}
pub fn last(t: i64, time: i64) -> String {
    let sec = (time - t).max(0) / 1000;
    let units = match sec {
        0..60 => format!("{sec} 秒"),
        60..3600 => format!("{} 分钟", sec / 60),
        _ => {
            let (up, a, b) = if sec < 86400 {
                (3600, "小时", "分钟")
            } else {
                (86400, "天", "小时")
            };
            let low = sec % up / if up == 3600 { 60 } else { 3600 };
            let mut span = format!("{} {a}", sec / up);
            if low > 0 {
                span += &format!(" {low} {b}");
            }
            span
        }
    };
    format!("距上次调用 {units}")
}
pub fn number(n: u64) -> String {
    let s = n.to_string();
    let mut answer = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            answer.push(',');
        }
        answer.push(c);
    }
    answer
}
pub fn short(n: u64) -> String {
    let x = n as f64;
    match n {
        0..1000 => n.to_string(),
        1000..1_000_000 => format!("{:.1}k", x / 1e3),
        1_000_000..1_000_000_000 => format!("{:.2}M", x / 1e6),
        _ => format!("{:.2}B", x / 1e9),
    }
}
pub fn percentage(a: u64, b: u64) -> String {
    if b == 0 {
        "—".into()
    } else {
        format!("{:.1}%", 100. * a as f64 / b as f64)
    }
}
pub fn usd(d: Option<f64>, k: usize) -> String {
    d.map_or_else(
        || "—".to_owned(),
        |v| format!("{}{:.*}", '$', if v > 0. && v < 0.001 { 5 } else { k }, v),
    )
}
pub fn model(name: &str) -> String {
    if let Some((v, s)) = name
        .strip_prefix("gpt-")
        .and_then(|rest| rest.split_once('-'))
        && let Some(c) = s.chars().next()
        && v.starts_with(|c: char| c.is_ascii_digit())
    {
        return format!("GPT-{v} {}{}", c.to_uppercase(), &s[c.len_utf8()..]);
    }
    name.to_owned()
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub tab: usize,
    pub mode: usize,
    pub range: usize,
    pub rank: usize,
    pub metric: usize,
    pub year: i32,
    pub page: usize,
    pub filter: String,
    pub session_key: String,
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub scroll: i32,
    pub display: String,
    pub multiplier: f64,
    pub fx: f64,
    pub prices: BTreeMap<String, [f64; 3]>,
}
impl Default for Settings {
    fn default() -> Self {
        let today = Local::now().date_naive();
        Self {
            tab: 1,
            mode: 1,
            range: 0,
            rank: 0,
            metric: 0,
            year: today.year(),
            page: 0,
            filter: String::new(),
            session_key: String::new(),
            from: today - chrono::Duration::days(6),
            to: today,
            scroll: 0,
            display: "auto".into(),
            multiplier: 1.,
            fx: 0.,
            prices: BTreeMap::new(),
        }
    }
}
impl Settings {
    pub fn load(dir: &Path) -> Self {
        let mut p: Self = fs::read(dir.join("preferences.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        p.tab = p.tab.clamp(1, 3);
        p.mode = p.mode.min(2);
        p.range = p.range.min(6);
        p.rank = p.rank.min(1);
        p.metric = p.metric.min(3);
        p.year = p.year.clamp(2000, Local::now().year());
        p.scroll = p.scroll.clamp(0, 100000);
        if !DISPLAY.iter().any(|x| x.0 == p.display) {
            p.display = "auto".into();
        }
        if p.multiplier <= 0. {
            p.multiplier = 1.;
        }
        p.fx = p.fx.clamp(0., 100.);
        p.prices
            .retain(|_, row| row.iter().all(|x| *x >= 0. && x.is_finite()));
        if p.from > p.to || p.from.year() < 1970 || p.to.year() > 9998 {
            p.from = Self::default().from;
            p.to = Self::default().to;
        }
        p
    }
    pub fn store(&self, dir: &Path) -> std::io::Result<()> {
        let tmp = dir.join("preferences.json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(&tmp, dir.join("preferences.json"))
    }
    pub fn span(&self, time: i64, oldest: i64) -> (i64, i64) {
        let today = midnight(date(time).date_naive());
        match self.range {
            1 => (time - DAY, time),
            2..=4 => (today - [6, 13, 29][self.range - 2] * DAY, time),
            5 => (today.min(oldest), time),
            6 => (
                midnight(self.from),
                midnight(self.to.succ_opt().unwrap_or(self.to)) - 1,
            ),
            _ => (today, time),
        }
    }
    pub fn base(&self, name: &str) -> Option<[f64; 3]> {
        self.prices
            .get(name)
            .copied()
            .or_else(|| DEFAULTS.iter().find(|v| v.0 == name).map(|v| v.1))
    }
    pub fn parts(&self, r: &Row) -> Option<[f64; 3]> {
        if r.13 != 0 {
            return None;
        }
        let [i, c, o] = self.base(&r.4)?;
        let long = r.5 > 272000 && !self.prices.contains_key(&r.4);
        Some(
            [
                (r.5 - r.6) as f64 * i * if long { 2. } else { 1. },
                r.6 as f64 * c * if long { 2. } else { 1. },
                r.7 as f64 * o * if long { 1.5 } else { 1. },
            ]
            .map(|x| x * self.multiplier / 1e6),
        )
    }
}
#[derive(Default, Clone, Debug)]
pub struct Totals {
    pub input: u64,
    pub cache: u64,
    pub output: u64,
    pub reasoning: u64,
    pub n: u64,
    pub ms: u64,
    pub timed: u64,
    pub first: u64,
    pub unknown: u64,
    pub price: f64,
    pub t: i64,
}
impl Totals {
    pub fn add(&mut self, r: &Row, p: &Settings) {
        self.input += r.5;
        self.cache += r.6;
        self.output += r.7;
        self.reasoning += r.8;
        self.n += 1;
        self.t = self.t.max(r.0);
        self.ms += r.10;
        if r.10 != 0 {
            self.timed += r.7;
        }
        if r.11 > 0 {
            self.first = r.11;
        }
        if let Some(cost) = p.parts(r) {
            self.price += cost.iter().sum::<f64>();
        } else {
            self.unknown += 1;
        }
    }
    pub fn sum(&self) -> u64 {
        self.input + self.output
    }
    pub fn cost(&self) -> Option<f64> {
        (self.n == 0 || self.unknown < self.n).then_some(self.price)
    }
    pub fn speed(&self) -> f64 {
        if self.ms > 0 {
            self.timed as f64 * 1000. / self.ms as f64
        } else {
            0.
        }
    }
    pub fn speed_text(&self) -> String {
        if self.ms > 0 {
            format!("{:.1}", self.speed())
        } else {
            "—".into()
        }
    }
    pub fn metric(&self, n: usize) -> f64 {
        [self.sum() as f64, self.price, self.speed(), self.n as f64][n]
    }
}
#[derive(Clone, Debug)]
pub struct Limit {
    pub weekly: bool,
    pub remaining: f32,
    pub reset: i64,
}
impl Limit {
    pub fn value(&self) -> String {
        format!("{}%", self.remaining)
    }
}
pub fn limits(s: &Snapshot, time: i64) -> Vec<Limit> {
    let Some(q) = &s.quota else { return vec![] };
    [(false, q.short), (true, q.week)]
        .into_iter()
        .filter_map(|(weekly, item)| {
            let (n, reset) = item?;
            (reset > time).then_some(Limit {
                weekly,
                remaining: ((n * 10.).round() / 10.) as f32,
                reset,
            })
        })
        .collect()
}
pub fn widget(s: &Snapshot, p: &Settings, time: i64) -> (Display, String) {
    let mut active = limits(s, time);
    let kind = p.display.as_str();
    if (kind == "tokens" || kind == "auto" && active.is_empty())
        && (!s.loading || !s.rows.is_empty())
    {
        let start = midnight(date(time).date_naive());
        let total = s
            .rows
            .iter()
            .take_while(|r| r.0 >= start)
            .map(|r| r.5 + r.7)
            .sum();
        return (
            Display::Single(short(total), None),
            format!("TokenLilt · 今日 {} Token", number(total)),
        );
    }
    active.retain(|a| kind == "auto" || kind == "week" && a.weekly || kind == "short" && !a.weekly);
    let tip = active
        .iter()
        .map(|a| {
            format!(
                "{} {} {} 重置",
                if a.weekly { "周" } else { "5h" },
                a.value(),
                date(a.reset).format("%m-%d %H:%M")
            )
        })
        .collect::<Vec<_>>()
        .join(" / ");
    let value = match active.as_slice() {
        [a, b] => Display::Dual([a.remaining, b.remaining]),
        [a] => Display::Single(a.value(), Some(a.remaining)),
        _ => Display::Single("—".into(), None),
    };
    (
        value,
        format!(
            "TokenLilt · {}",
            if tip.is_empty() {
                "等待 Codex 更新额度"
            } else {
                &tip
            }
        ),
    )
}
pub fn project(s: &Snapshot, id: usize) -> String {
    let a = &s.sessions[id];
    format!("{} · {}", a.0, a.1)
}
pub fn title(s: &Snapshot, id: usize) -> &str {
    let a = &s.sessions[id].3;
    if a.is_empty() { "未命名对话" } else { a }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(t: i64) -> Row {
        Row(
            t,
            0,
            0,
            1,
            "gpt-6.3-astra".into(),
            300000,
            100000,
            2000,
            200,
            20,
            1000,
            40,
            "medium".into(),
            0,
            0,
            true,
        )
    }
    #[test]
    fn auto_uses_live_limits_then_falls_back_to_today_for_api() {
        let t = now();
        let p = Settings::default();
        let mut s = Snapshot {
            rows: vec![row(t), row(midnight(date(t).date_naive()) - 1)],
            sessions: vec![],
            quota: Some(Default::default()),
            failed: 0,
            loading: false,
        };
        let q = s.quota.as_mut().unwrap();
        q.short = Some((82., t + 1));
        q.week = Some((37., t + 2));
        assert_eq!(widget(&s, &p, t).0, Display::Dual([82., 37.]));
        assert_eq!(
            widget(&s, &p, t + 1).0,
            Display::Single("37%".to_owned(), Some(37.))
        );
        s.quota = None;
        assert_eq!(
            widget(&s, &p, t).0,
            Display::Single("302.0k".to_owned(), None)
        );
    }
    #[test]
    fn costs_apply_long_context_threshold_only_to_defaults() {
        let mut p = Settings::default();
        let mut r = row(1);
        assert_eq!(p.parts(&r), Some([3.2, 0.08, 0.12]));
        r.5 = 272000;
        assert_eq!(p.parts(&r), Some([1.376, 0.04, 0.08]));
        r.5 = 300000;
        p.multiplier = 2.;
        p.prices.insert(r.4.clone(), [1., 0.5, 5.]);
        assert_eq!(p.parts(&r), Some([0.4, 0.1, 0.02]));
        r.13 = 1;
        assert_eq!(p.parts(&r), None);
    }
    #[test]
    fn imported_preferences_round_trip_and_bound_calendar() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("preferences.json"),br#"{"tab":2,"mode":0,"range":6,"scroll":47,"from":"2026-10-01","to":"2026-12-28","sessionKey":"demo","fx":7.25,"multiplier":1.5,"prices":{"test":[1,2,3]},"display":"week"}"#).unwrap();
        let p = Settings::load(tmp.path());
        assert_eq!((p.tab, p.mode, p.range, p.scroll), (2, 0, 6, 47));
        assert_eq!(p.session_key, "demo");
        assert_eq!(p.display, "week");
        assert_eq!((p.fx, p.multiplier), (7.25, 1.5));
        assert_eq!(p.base("test"), Some([1., 2., 3.]));
        assert_eq!(
            p.span(1, 0),
            (midnight(p.from), midnight(p.to.succ_opt().unwrap()) - 1)
        );
        p.store(tmp.path()).unwrap();
        assert_eq!(
            serde_json::to_value(&p).unwrap(),
            serde_json::to_value(Settings::load(tmp.path())).unwrap()
        );
    }
    #[test]
    fn invalid_settings_do_not_crash_the_panel() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("preferences.json");
        fs::write(&path,br#"{"tab":50,"range":98,"metric":36,"scroll":-23,"multiplier":0,"prices":{"bad":[-1,0,1]}}"#).unwrap();
        let p = Settings::load(tmp.path());
        assert_eq!((p.tab, p.range, p.metric, p.scroll), (3, 6, 3, 0));
        assert_eq!(p.multiplier, 1.);
        assert!(p.prices.is_empty());
        fs::write(&path, b"{").unwrap();
        assert_eq!(Settings::load(tmp.path()).tab, 1);
    }
}
