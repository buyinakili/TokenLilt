//! Layout uses 96-DPI coordinates. Header and footer are fixed while the body scrolls.
use super::{canvas::*, model::*, theme::Palette};
use std::collections::BTreeMap;
pub const TOP: i32 = 47;
pub const FOOT: i32 = 25;
pub const PERIOD: [&str; 7] = ["今天", "1天", "7天", "14天", "30天", "全部", "自定义"];
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum List {
    Model,
    Session,
    Price,
    Year,
    Display,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Factor,
    Rate,
    Price(usize),
}
#[derive(Clone, Debug, PartialEq, Copy)]
pub enum Action {
    None,
    Tab(usize),
    Range(usize),
    Mode(usize),
    Rank(usize),
    Metric(usize),
    Detail(usize),
    Page(usize),
    Open(List),
    Date(bool),
    Edit(Field),
    Save,
    Reset,
    Refresh,
    Exit,
}
type Rect = Box4;
enum Item {
    Fill(u32, i32),
    Text(String, i32, u32, u32, bool),
    Arc(f32, f32, u32, f32),
    Age(i64, u32),
    Chevron(u32),
    SelectedTab,
}
pub struct Hit {
    pub b: Rect,
    pub action: Action,
    pub tip: String,
    pub last: Option<i64>,
}
#[derive(Default)]
pub struct Scene {
    items: Vec<(Rect, Item)>,
    pub hits: Vec<Hit>,
    pub lists: BTreeMap<List, Vec<(String, String)>>,
    pub bottom: i32,
    pub footer: String,
    pub max_page: usize,
}
impl Scene {
    pub fn text(
        &mut self,
        b: Rect,
        label: impl Into<String>,
        size: i32,
        color: u32,
        align: u32,
        bold: bool,
    ) {
        self.items
            .push((b, Item::Text(label.into(), size, color, align, bold)));
    }
    pub fn age(&mut self, b: Rect, t: i64, c: u32) {
        self.items.push((b, Item::Age(t, c)));
    }
    pub fn fill(&mut self, b: Rect, col: u32, r: i32) {
        self.items.push((b, Item::Fill(col, r)));
    }
    pub fn arc(&mut self, b: Rect, start: f32, sweep: f32, c: u32, w: f32) {
        self.items.push((b, Item::Arc(start, sweep, c, w)));
    }
    pub fn rule(&mut self, y: i32, p: Palette) {
        self.fill([13, y, 474, 1], p.tint(12), 0);
    }
    pub fn hit(&mut self, b: Rect, a: Action, tip: impl Into<String>, last: Option<i64>) {
        self.hits.push(Hit {
            b,
            action: a,
            tip: tip.into(),
            last,
        });
    }
    pub fn click(&mut self, b: Rect, a: Action) {
        self.hit(b, a, "", None);
    }
    pub fn tabs(
        &mut self,
        (x, y): (i32, i32),
        labels: &[&str],
        widths: &[i32],
        active: usize,
        action: fn(usize) -> Action,
        p: Palette,
    ) {
        let w = widths.iter().sum::<i32>() + labels.len() as i32 + 3;
        self.fill([x, y, w, 25], p.tint(5), 8);
        let mut left = x + 2;
        for (j, (&l, &w)) in labels.iter().zip(widths).enumerate() {
            let b = [left, y + 2, w, 21];
            let on = j == active;
            if on {
                self.items.push((b, Item::SelectedTab));
            }
            self.text(b, l, 11, p.ink, C, false);
            self.click(b, action(j));
            left += w + 1;
        }
    }
    pub fn period(&mut self, x: i32, y: i32, a: &Settings, p: Palette) {
        self.tabs(
            (x, y),
            &PERIOD,
            &[29, 25, 25, 31, 31, 31, 44],
            a.range,
            Action::Range,
            p,
        );
    }
    pub fn dates(&mut self, y: i32, a: &Settings, p: Palette) {
        for (j, d) in [a.from, a.to].into_iter().enumerate() {
            let b = [14 + 153 * j as i32, y, 124, 26];
            self.boxed(b, p);
            self.text([b[0] + 7, y, 93, 26], d.to_string(), 12, p.ink, L, false);
            self.items
                .push(([b[0] + 103, y, 16, 26], Item::Chevron(p.tint(88))));
            self.click(b, Action::Date(j == 0));
        }
        self.text([139, y, 27, 26], "至", 11, p.tint(67), C, false);
    }
    pub fn boxed(&mut self, b: Rect, p: Palette) {
        self.fill(b, p.tint(12), 6);
        self.fill(inset(b, 1), p.tint(5), 5);
    }
    pub fn select(
        &mut self,
        b: Rect,
        l: List,
        options: Vec<(String, String)>,
        value: &str,
        p: Palette,
    ) {
        self.boxed(b, p);
        let [x, y, w, h] = b;
        let label = options
            .iter()
            .find(|e| e.0 == value)
            .or(options.first())
            .map(|s| s.1.clone())
            .unwrap_or_default();
        self.text(
            [x + 8, y, w - 27, h],
            label,
            if matches!(l, List::Session | List::Model) {
                11
            } else {
                12
            },
            p.ink,
            L,
            false,
        );
        self.items
            .push(([x + w - 21, y, 16, h], Item::Chevron(p.tint(88))));
        self.lists.insert(l, options);
        self.click(b, Action::Open(l));
    }
    pub fn paragraph(&mut self, x: i32, mut y: i32, w: i32, s: &str, size: i32, col: u32) -> i32 {
        for line in s.split('\n') {
            let mut used = 0.;
            let mut row = String::new();
            for c in line.chars() {
                let width = size as f32 * if c.is_ascii() { 0.57 } else { 1. };
                if used + width > w as f32 - 4. {
                    self.text([x, y, w, 22], row, size, col, L, false);
                    row = String::new();
                    used = 0.;
                    y += 22;
                }
                row.push(c);
                used += width;
            }
            self.text([x, y, w, 22], row, size, col, L, false);
            y += 22;
        }
        y
    }
    pub fn finish(&mut self, last: i32) {
        self.bottom = last;
    }
    pub fn draw(
        &self,
        c: &mut Canvas,
        scroll: i32,
        h: i32,
        p: Palette,
        (hover, focused): (Option<usize>, Option<usize>),
        time: i64,
    ) {
        c.clip([1, TOP, 498, h - FOOT - TOP]);
        for &(mut b, ref item) in &self.items {
            b[1] -= scroll;
            if b[1] + b[3] + 8 < TOP || b[1] - 8 >= h - FOOT {
                continue;
            }
            match item {
                Item::Fill(col, r) => c.fill(b, *col, *r),
                Item::Arc(start, sweep, col, w) => c.arc(b, *start, *sweep, *col, *w),
                _ => {}
            }
        }
        if let Some(hit) = hover.and_then(|i| self.hits.get(i)) {
            let mut b = hit.b;
            b[1] -= scroll;
            let chart = hit.action == Action::None && b[3] > 75;
            if chart {
                c.fill([b[0], b[1] + b[3] - 2, b[2], 2], p.accent, 1);
            } else if hit.action != Action::None {
                c.fill(
                    b,
                    p.tint(11),
                    if matches!(hit.action, Action::Detail(_)) {
                        0
                    } else {
                        5
                    },
                );
            }
        }
        for &(mut b, ref item) in &self.items {
            b[1] -= scroll;
            if b[1] + b[3] < TOP || b[1] >= h - FOOT {
                continue;
            }
            match item {
                Item::SelectedTab => c.fill(b, p.tint(16), 6),
                Item::Text(text, size, col, align, bold) => {
                    c.text(b, text, *size, *col, *align, *bold)
                }
                Item::Chevron(col) => c.chevron(b, *col, Direction::Down, false),
                Item::Age(t, col) => c.text(b, &last(*t, time), 11, *col, L, false),
                _ => {}
            }
        }
        if let Some(hit) = focused.and_then(|i| self.hits.get(i)) {
            let [x, y, w, h] = hit.b;
            c.fill([x + 3, y + h - scroll - 2, w - 6, 2], p.accent, 1);
        }
        c.restore();
    }
}
pub fn header(c: &mut Canvas, t: usize, p: Palette, hover: Option<usize>) {
    c.text([16, 1, 178, 45], "TokenLilt", 16, p.ink, L, true);
    for (i, l) in ["用量概览", "调用明细", "偏好设置"].iter().enumerate() {
        let b = [260 + 76 * i as i32, 9, 72, 30];
        let active = t == i + 1;
        if hover == Some(i + 1) || active {
            c.fill(b, p.tint(if active { 12 } else { 6 }), 15);
        }
        c.text(b, l, 12, p.ink, C, false);
    }
    c.fill([1, 46, 498, 1], p.tint(12), 0);
}
pub fn tooltip(c: &mut Canvas, p: Palette, hit: &Hit, mouse: (i32, i32), h: i32, time: i64) {
    if hit.tip.is_empty() {
        return;
    }
    let mut lines: Vec<String> = vec![];
    let mut w = 0;
    let mut parts: Vec<_> = hit.tip.lines().map(str::to_owned).collect();
    if let Some(t) = hit.last {
        parts.insert(1, last(t, time));
    }
    for (i, l) in parts.iter().enumerate() {
        // Measure once for the common case, then split long lines at character boundaries.
        let mut rest = l.as_str();
        while c.measure(rest, 12, i == 0) > 332 {
            let cuts: Vec<_> = rest.char_indices().map(|x| x.0).collect();
            if cuts.len() < 2 {
                break;
            }
            let fit = cuts.partition_point(|&end| c.measure(&rest[..end], 12, i == 0) <= 332);
            let end = cuts[fit.saturating_sub(1).max(1)];
            w = w.max(c.measure(&rest[..end], 12, i == 0));
            lines.push(rest[..end].to_owned());
            rest = &rest[end..];
        }
        w = w.max(c.measure(rest, 12, i == 0));
        lines.push(rest.to_owned());
    }
    w += 26;
    let height = (lines.len() as i32 * 21 + 18).min(h - 10);
    let x = (mouse.0 + 10).min(490 - w).max(5);
    let y = if mouse.1 + height + 20 < h {
        mouse.1 + 13
    } else {
        (mouse.1 - height - 10).max(5)
    };
    c.fill([x, y, w, height], p.tint(12), 8);
    c.fill([x + 1, y + 1, w - 2, height - 2], p.tint(5), 7);
    for (j, l) in lines.iter().take(((height - 10) / 21) as usize).enumerate() {
        c.text(
            [x + 13, y + 9 + j as i32 * 21, w - 24, 21],
            l,
            12,
            p.ink,
            L,
            j == 0,
        );
    }
}

#[test]
fn selection_changes_background_only() {
    let p = Palette::parse("", true);
    let labels = |active| {
        let mut scene = Scene::default();
        scene.tabs(
            (0, 0),
            &["按轮", "按步查看 (99)", "总汇总"],
            &[32, 96, 43],
            active,
            Action::Mode,
            p,
        );
        let mut selected = None;
        let mut text = vec![];
        for (bounds, item) in scene.items {
            match item {
                Item::SelectedTab => selected = Some(bounds),
                Item::Text(s, sz, color, align, bold) => {
                    text.push((bounds, s, sz, color, align, bold))
                }
                _ => {}
            }
        }
        assert_eq!(selected, Some(text[active].0));
        text
    };
    assert_eq!(labels(0), labels(1));
    assert_eq!(labels(1), labels(2));
}
