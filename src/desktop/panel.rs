//! Panel state is independent of live usage so scrolling, tooltips, and form
//! edits can stay stable while the pill continues to use the latest report.
use super::{
    canvas::{self, *},
    controls::*,
    layout::{height, width},
    model::*,
    render::Display,
    scene::*,
    theme::Palette,
    views,
};
use anyhow::Result;
use chrono::{Local, NaiveDate};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use tokenlilt::report::Snapshot;
use windows_sys::Win32::{Foundation::*, UI::Input::KeyboardAndMouse::*};

#[derive(Debug, Default, PartialEq)]
pub enum Command {
    #[default]
    None,
    Close,
    Exit,
    Refresh,
}
pub struct Panel {
    pub hwnd: HWND,
    pub prefs: Settings,
    pub scene: Scene,
    dir: PathBuf,
    pub live: Arc<Snapshot>,
    current: Arc<Snapshot>,
    pub expanded: Option<usize>,
    pub choices: Option<Choices>,
    pub calendar: Option<Calendar>,
    price: String,
    draft: [String; 3],
    pub editor: Option<Editor>,
    pub hover: Option<usize>,
    pub mouse: (i32, i32),
    header: Option<usize>,
    focus: Option<usize>,
    pub h: i32,
    scale: f32,
    wpx: i32,
    hpx: i32,
    pub palette: Palette,
    drag: Option<(i32, i32)>,
    pub visible: bool,
    failed: bool,
    note: Option<(String, Instant)>,
    pending_save: Option<Instant>,
    last_clock: i64,
}
impl Panel {
    pub fn new(hwnd: HWND, dir: &Path, palette: Palette) -> Self {
        let snap = Arc::new(Snapshot {
            loading: true,
            failed: 0,
            rows: vec![],
            sessions: vec![],
            quota: None,
        });
        let prefs = Settings::load(dir);
        Self {
            hwnd,
            prefs,
            scene: Scene::default(),
            dir: dir.into(),
            live: snap.clone(),
            current: snap,
            expanded: None,
            choices: None,
            calendar: None,
            editor: None,
            price: String::new(),
            draft: Default::default(),
            hover: None,
            mouse: (-1, -1),
            header: None,
            focus: None,
            h: 540,
            scale: 1.,
            wpx: 500,
            hpx: 540,
            palette,
            drag: None,
            visible: false,
            failed: false,
            note: None,
            pending_save: None,
            last_clock: 0,
        }
    }
    fn save(&mut self) {
        self.pending_save = None;
        if self.prefs.store(&self.dir).is_err() {
            self.note("偏好设置写入失败");
        }
    }
    fn note(&mut self, s: &str) {
        self.note = Some((s.into(), Instant::now()));
    }
    pub fn resize(&mut self, rect: RECT, scale: f32) {
        self.wpx = width(rect);
        self.hpx = height(rect);
        self.scale = scale.min(self.wpx as f32 / 500.).max(0.25);
        self.h = (self.hpx as f32 / self.scale).round() as i32;
    }
    pub fn pointer(&self, lp: isize) -> (i32, i32) {
        (
            ((lp as i16) as f32 / self.scale) as i32,
            (((lp >> 16) as i16) as f32 / self.scale) as i32,
        )
    }
    pub fn pill(&self) -> (Display, String) {
        widget(&self.live, &self.prefs, now())
    }
    fn hold(&self) -> bool {
        self.visible
            && (self.editor.is_some()
                || self.choices.is_some()
                || self.calendar.is_some()
                || self.expanded.is_some()
                || self.drag.is_some()
                || self.prefs.page > 0
                || self
                    .hover
                    .and_then(|i| self.scene.hits.get(i))
                    .is_some_and(|x| !x.tip.is_empty()))
    }
    fn sync(&mut self) {
        if !Arc::ptr_eq(&self.current, &self.live) {
            // A row index from an old snapshot can now refer to another call.
            self.expanded = None;
        }
        self.current = self.live.clone();
        if !self.current.loading {
            if !self.prefs.filter.is_empty()
                && !self.current.rows.iter().any(|r| r.4 == self.prefs.filter)
            {
                self.prefs.filter.clear();
            }
            if !self.prefs.session_key.is_empty()
                && !self
                    .current
                    .sessions
                    .iter()
                    .any(|s| s.4 == self.prefs.session_key)
            {
                self.prefs.session_key.clear();
            }
        }
    }
    pub fn receive(&mut self, s: Option<Arc<Snapshot>>) {
        self.failed = s.is_none();
        if let Some(s) = s {
            self.live = s;
        }
        if !self.hold() || self.current.loading || self.failed {
            self.sync();
            if self.visible {
                self.rebuild();
            }
        }
    }
    pub fn open(&mut self, visible: bool) {
        self.visible = visible;
        self.hover = None;
        self.header = None;
        self.focus = None;
        self.mouse = (-1, -1);
        self.drag = None;
        if !visible {
            self.end_edit(true);
            self.choices = None;
            self.calendar = None;
            self.save();
            self.scene = Scene::default();
            canvas::clear();
        }
        self.sync();
        if visible {
            self.rebuild();
        }
    }
    pub fn rebuild(&mut self) {
        if self.prefs.tab == 3 && self.price.is_empty() {
            self.price = views::price_models(&self.current, &self.prefs)
                .into_iter()
                .next()
                .unwrap_or_default();
            self.load_draft();
        }
        self.scene = views::build(
            &self.current,
            &self.prefs,
            self.palette,
            self.expanded,
            (&self.price, &self.draft),
            now(),
            self.failed,
        );
        if !self.current.loading && !self.failed {
            self.prefs.page = self.prefs.page.min(self.scene.max_page);
            self.prefs.scroll = self.prefs.scroll.clamp(0, self.max_scroll());
        }
        if self.choices.as_ref().is_some_and(|ch| {
            self.scene
                .lists
                .get(&ch.kind)
                .is_none_or(|v| v.len() != ch.count)
        }) {
            self.choices = None;
        }
        self.hover = self.hit(self.mouse);
        if self.focus.is_some_and(|i| i >= self.scene.hits.len()) {
            self.focus = None;
        }
    }
    pub fn tick(&mut self, time: i64) -> bool {
        if self
            .pending_save
            .is_some_and(|t| t.elapsed() > Duration::from_millis(200))
        {
            self.save();
        }
        if !self.visible {
            return false;
        }
        let expired = self
            .note
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed() > Duration::from_secs(3));
        if expired {
            self.note = None;
        }
        let fresh = !self.hold() && !Arc::ptr_eq(&self.live, &self.current);
        let minute = self.last_clock / 60000 != time / 60000;
        let second = self.last_clock / 1000 != time / 1000;
        self.last_clock = time;
        if fresh || (minute && !self.hold() && self.prefs.tab != 3) {
            self.sync();
            self.rebuild();
            return true;
        }
        expired || (second && self.prefs.tab == 2)
    }
    fn load_draft(&mut self) {
        self.draft = self
            .prefs
            .base(&self.price)
            .map(|values| values.map(|n| n.to_string()))
            .unwrap_or_default();
    }
    fn value(&self, f: Field) -> String {
        match f {
            Field::Price(i) => self.draft[i].clone(),
            Field::Factor => self.prefs.multiplier.to_string(),
            Field::Rate => {
                if self.prefs.fx > 0. {
                    self.prefs.fx.to_string()
                } else {
                    String::new()
                }
            }
        }
    }
    fn end_edit(&mut self, commit: bool) {
        let Some(e) = self.editor.take() else {
            return;
        };
        let field = e.field;
        let text = e.text();
        drop(e);
        if self.visible {
            unsafe {
                SetFocus(self.hwnd);
            }
        }
        if !commit {
            return;
        }
        let parsed = text
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v >= 0.);
        match field {
            Field::Price(i) => self.draft[i] = text,
            Field::Factor => {
                if let Some(v) = parsed.filter(|&v| v >= 0.0001) {
                    self.prefs.multiplier = v;
                } else {
                    self.note("费用倍率至少为 0.0001");
                }
            }
            Field::Rate => {
                if text.is_empty() {
                    self.prefs.fx = 0.;
                } else if let Some(v) = parsed.filter(|&v| v <= 100.) {
                    self.prefs.fx = v;
                } else {
                    self.note("请输入 0 到 100 的汇率");
                }
            }
        }
        self.save();
    }
    fn selected(&self, l: List) -> String {
        match l {
            List::Display => self.prefs.display.clone(),
            List::Price => self.price.clone(),
            List::Session => self.prefs.session_key.clone(),
            List::Year => self.prefs.year.to_string(),
            List::Model => self.prefs.filter.clone(),
        }
    }
    fn choose(&mut self, i: usize) {
        if let Some(menu) = self.choices.take()
            && let Some((val, _)) = self.scene.lists.get(&menu.kind).and_then(|v| v.get(i))
        {
            match menu.kind {
                List::Model => self.prefs.filter = val.clone(),
                List::Session => self.prefs.session_key = val.clone(),
                List::Year => self.prefs.year = val.parse().unwrap_or(self.prefs.year),
                List::Price => {
                    self.price = val.clone();
                    self.load_draft();
                }
                List::Display => self.prefs.display = val.clone(),
            }
            self.prefs.page = 0;
            self.expanded = None;
            self.sync();
            self.rebuild();
            self.save();
        }
    }
    fn day(&mut self, from: bool, d: NaiveDate) {
        self.calendar = None;
        if from {
            self.prefs.from = d;
            self.prefs.to = self.prefs.to.max(d);
        } else {
            self.prefs.to = d;
            self.prefs.from = self.prefs.from.min(d);
        }
        self.prefs.page = 0;
        self.expanded = None;
        self.sync();
        self.rebuild();
        self.save();
    }
    pub fn act(&mut self, action: Action, mut b: Box4) -> Command {
        b[1] -= self.prefs.scroll;
        let mut reset = false;
        self.note = None;
        match action {
            Action::Tab(t) => {
                self.prefs.tab = t;
                reset = true;
                if t == 2 {
                    self.prefs.filter.clear();
                    self.prefs.session_key.clear();
                }
            }
            Action::Range(r) => {
                self.prefs.range = r;
                reset = true;
            }
            Action::Mode(m) => {
                self.prefs.mode = m;
                reset = true;
            }
            Action::Rank(r) => self.prefs.rank = r,
            Action::Metric(m) => self.prefs.metric = m,
            Action::Detail(i) => {
                self.expanded = if self.expanded == Some(i) {
                    None
                } else {
                    Some(i)
                };
                self.rebuild();
                return Command::None;
            }
            Action::Page(i) => self.prefs.page = i,
            Action::Open(l) => {
                let list = &self.scene.lists[&l];
                if !list.is_empty() {
                    let current = self.selected(l);
                    let at = list.iter().position(|x| x.0 == current).unwrap_or(0);
                    self.choices = Some(Choices::new(l, b, self.h, list.len(), at));
                }
                return Command::None;
            }
            Action::Date(from) => {
                self.calendar = Some(Calendar::new(
                    from,
                    if from { self.prefs.from } else { self.prefs.to },
                    b,
                    self.h,
                ));
                return Command::None;
            }
            Action::Edit(f) => {
                self.editor =
                    Editor::new(self.hwnd, b, self.scale, self.palette, f, &self.value(f));
                return Command::None;
            }
            Action::Save => {
                let values = self
                    .draft
                    .each_ref()
                    .map(|x| x.parse::<f64>().ok().filter(|x| x.is_finite() && *x >= 0.));
                if let [Some(i), Some(c), Some(o)] = values {
                    self.prefs.prices.insert(self.price.clone(), [i, c, o]);
                    self.note("已保存单价");
                } else {
                    self.note("请填写三个非负单价");
                }
            }
            Action::Reset => {
                self.prefs.prices.remove(&self.price);
                self.load_draft();
                self.note("已还原默认单价");
            }
            Action::Refresh => {
                self.note("刷新中…");
                return Command::Refresh;
            }
            Action::Exit => {
                self.save();
                return Command::Exit;
            }
            Action::None => return Command::None,
        }
        if reset {
            self.prefs.page = 0;
            self.prefs.scroll = 0;
        }
        self.expanded = None;
        if self.prefs.page == 0 {
            self.sync();
        }
        self.rebuild();
        self.save();
        Command::None
    }
    fn hit(&self, (x, y): (i32, i32)) -> Option<usize> {
        if y < TOP || y >= self.h - FOOT {
            return None;
        }
        self.scene
            .hits
            .iter()
            .rposition(|hit| within(hit.b, (x, y + self.prefs.scroll)))
    }
    fn max_scroll(&self) -> i32 {
        (self.scene.bottom - self.h + FOOT).max(0)
    }
    fn thumb(&self) -> Box4 {
        let area = self.h - TOP - FOOT;
        let max = self.max_scroll();
        let size = (area * area / (area + max).max(1)).max(22).min(area);
        [
            493,
            TOP + (area - size) * self.prefs.scroll.min(max) / max.max(1),
            6,
            size,
        ]
    }
    fn scroll(&mut self, n: i32) {
        let max = self.max_scroll();
        self.prefs.scroll = n.clamp(0, max);
        self.hover = None;
        self.focus = None;
        self.pending_save = Some(Instant::now());
    }
    pub fn motion(&mut self, pt: (i32, i32)) -> bool {
        if self.drag.is_some() && pt == (-1, -1) {
            return false;
        }
        let old = self.mouse;
        self.mouse = pt;
        if let Some((start, base)) = self.drag {
            let n = base
                + (pt.1 - start) * self.max_scroll()
                    / (self.h - TOP - FOOT - self.thumb()[3]).max(1);
            self.scroll(n);
            return true;
        }
        if let Some(menu) = &mut self.choices {
            if let Some(i) = menu.hit(pt)
                && i != menu.at
            {
                menu.at = i;
                return true;
            }
            return false;
        }
        if self.calendar.is_some() {
            return true;
        }
        let header = (1..=3).find(|i| within([260 + (*i as i32 - 1) * 76, 9, 72, 30], pt));
        let h = self.hit(pt);
        let update = h != self.hover
            || header != self.header
            || old != pt && h.is_some_and(|i| !self.scene.hits[i].tip.is_empty());
        self.hover = h;
        self.header = header;
        update
    }
    pub fn down(&mut self, pt: (i32, i32)) -> Command {
        self.mouse = pt;
        self.focus = None;
        if let Some(m) = &self.choices {
            if let Some(i) = m.hit(pt) {
                self.choose(i);
            } else {
                self.choices = None;
            }
            return Command::None;
        }
        if let Some(cal) = &mut self.calendar {
            if !within(cal.area, pt) {
                self.calendar = None;
            } else if cal.click(pt) {
                let d = cal.day;
                let f = cal.from;
                self.day(f, d);
            }
            return Command::None;
        }
        if self.editor.is_some() {
            self.end_edit(true);
            self.rebuild();
        }
        if pt.0 > 489 && pt.1 >= TOP && pt.1 < self.h - FOOT && self.max_scroll() > 0 {
            let r = self.thumb();
            if (r[1]..r[1] + r[3]).contains(&pt.1) {
                self.drag = Some((pt.1, self.prefs.scroll));
                unsafe {
                    SetCapture(self.hwnd);
                }
            } else {
                self.scroll(self.prefs.scroll + (self.h - 90) * if pt.1 < r[1] { -1 } else { 1 });
            }
            return Command::None;
        }
        self.motion(pt);
        if let Some(i) = self.header {
            return self.act(Action::Tab(i), [0; 4]);
        }
        if let Some(i) = self.hover {
            let hit = &self.scene.hits[i];
            return self.act(hit.action, hit.b);
        }
        Command::None
    }
    pub fn up(&mut self) {
        if self.drag.take().is_some() {
            unsafe {
                ReleaseCapture();
            }
            self.save();
        }
    }
    pub fn wheel(&mut self, d: i32) {
        if let Some(m) = &mut self.choices {
            m.scroll(d.signum() * 3);
        } else if let Some(c) = &mut self.calendar {
            c.shift(d.signum());
        } else {
            if self.editor.is_some() {
                self.end_edit(true);
                self.rebuild();
            }
            self.scroll(self.prefs.scroll + d);
        }
    }
    pub fn char_input(&mut self, ch: char) {
        if let Some(m) = &mut self.choices {
            m.find(&self.scene, ch);
        }
    }
    pub fn key(&mut self, key: u16) -> Command {
        if let Some(e) = &self.editor {
            if key == VK_UP || key == VK_DOWN {
                e.step(key == VK_UP);
                return Command::None;
            }
            if !matches!(key, VK_ESCAPE | VK_RETURN | VK_TAB) {
                return Command::None;
            }
            let field = e.field;
            self.end_edit(key != VK_ESCAPE);
            self.rebuild();
            self.focus = self
                .scene
                .hits
                .iter()
                .position(|x| x.action == Action::Edit(field));
            if key != VK_TAB {
                return Command::None;
            }
        }
        if let Some(m) = &mut self.choices {
            match key {
                VK_RETURN | VK_SPACE | VK_TAB => {
                    let i = m.at;
                    self.choose(i);
                }
                VK_ESCAPE => self.choices = None,
                VK_UP => m.step(-1),
                VK_DOWN => m.step(1),
                VK_HOME => m.step(-(m.count as i32)),
                VK_END => m.step(m.count as i32),
                VK_PRIOR => m.step(-(m.n as i32)),
                VK_NEXT => m.step(m.n as i32),
                _ => {}
            }
            return Command::None;
        }
        if let Some(c) = &mut self.calendar {
            match key {
                VK_RETURN | VK_SPACE => {
                    let f = c.from;
                    let d = c.day;
                    self.day(f, d);
                }
                VK_ESCAPE => self.calendar = None,
                VK_HOME => c.day = Local::now().date_naive(),
                VK_LEFT => c.days(-1),
                VK_RIGHT => c.days(1),
                VK_UP => c.days(-7),
                VK_DOWN => c.days(7),
                VK_PRIOR => c.shift(-1),
                VK_NEXT => c.shift(1),
                _ => {}
            }
            return Command::None;
        }
        match key {
            VK_ESCAPE => return Command::Close,
            VK_TAB => {
                let backwards = unsafe { GetKeyState(VK_SHIFT as i32) < 0 };
                let n = self.scene.hits.len();
                for offset in 1..=n {
                    let i = (self.focus.unwrap_or(if backwards { 0 } else { n - 1 })
                        + if backwards { n - offset } else { offset })
                        % n;
                    let hit = &self.scene.hits[i];
                    if hit.action == Action::None {
                        continue;
                    }
                    let b = hit.b;
                    let action = hit.action;
                    let min = b[1] + b[3] - self.h + FOOT + 2;
                    self.scroll(self.prefs.scroll.max(min).min(b[1] - TOP));
                    self.focus = Some(i);
                    if matches!(action, Action::Edit(_)) {
                        self.act(action, b);
                    }
                    break;
                }
            }
            VK_RETURN | VK_SPACE => {
                if let Some(i) = self.focus {
                    let hit = &self.scene.hits[i];
                    return self.act(hit.action, hit.b);
                }
            }
            VK_PRIOR => self.wheel(-self.h + 95),
            VK_NEXT => self.wheel(self.h - 95),
            VK_UP => self.wheel(-34),
            VK_DOWN => self.wheel(34),
            VK_HOME => self.scroll(0),
            VK_END => self.scroll(self.max_scroll()),
            _ => {}
        }
        Command::None
    }
    pub fn draw(&self, save: Option<&Path>) -> Result<()> {
        if !self.visible {
            return Ok(());
        }
        let p = self.palette;
        let h = self.h;
        let time = now();
        canvas::frame(
            self.hwnd,
            self.wpx,
            self.hpx,
            self.scale,
            |c| {
                c.fill([0, 0, 503, h + 2], p.tint(12), 0);
                c.fill([1, 1, 498, h - 2], p.bg, 10);
                header(c, self.prefs.tab, p, self.header);
                self.scene
                    .draw(c, self.prefs.scroll, h, p, (self.hover, self.focus), time);
                if self.max_scroll() > 0 {
                    c.fill(self.thumb(), p.tint(45), 3);
                }
                c.fill([1, h - FOOT, 498, 1], p.tint(12), 0);
                let note = self
                    .note
                    .as_ref()
                    .map_or(self.scene.footer.as_str(), |v| &v.0);
                c.text([15, h - FOOT, 350, 24], note, 11, p.tint(67), L, false);
                c.text(
                    [366, h - FOOT, 119, 24],
                    "API 费用估算",
                    11,
                    p.tint(67),
                    R,
                    false,
                );
                if let Some(m) = &self.choices {
                    m.draw(c, p, &self.scene);
                } else if let Some(d) = &self.calendar {
                    d.draw(c, p, self.mouse);
                } else if let Some(i) = self.hover
                    && self.editor.is_none()
                    && let Some(hit) = self.scene.hits.get(i)
                {
                    tooltip(c, p, hit, self.mouse, h, time, self.prefs.tab == 2);
                }
            },
            save,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokenlilt::report::Row;
    fn sample(n: usize) -> Arc<Snapshot> {
        let t = now() - 5;
        Arc::new(Snapshot {
            rows: (0..n)
                .map(|i| {
                    Row(
                        t,
                        i % 2,
                        i / 2,
                        n - i,
                        "test".into(),
                        97,
                        20,
                        3,
                        0,
                        0,
                        0,
                        0,
                        "".into(),
                        0,
                        0,
                        true,
                    )
                })
                .collect(),
            sessions: ["A", "B"]
                .map(|key| {
                    (
                        "project".into(),
                        "short".into(),
                        1,
                        format!("dialog-{key}"),
                        key.into(),
                    )
                })
                .to_vec(),
            quota: None,
            failed: 0,
            loading: false,
        })
    }
    #[test]
    fn hover_and_paging_hold_only_the_table_then_resume() {
        let tmp = tempfile::tempdir().unwrap();
        let mut panel = Panel::new(std::ptr::null_mut(), tmp.path(), Palette::parse("", true));
        panel.receive(Some(sample(26)));
        panel.open(true);
        panel.act(Action::Tab(2), [0; 4]);
        let h = panel
            .scene
            .hits
            .iter()
            .find(|h| h.action == Action::Detail(0))
            .unwrap();
        assert!(h.tip.starts_with("dialog-A"));
        panel.motion((h.b[0] + 4, h.b[1] + 4));
        panel.receive(Some(sample(27)));
        assert_eq!(panel.current.rows.len(), 26);
        assert_eq!(panel.live.rows.len(), 27);
        panel.motion((-1, -1));
        panel.tick(now());
        assert_eq!(panel.current.rows.len(), 27);
        panel.act(Action::Page(1), [0; 4]);
        panel.receive(Some(sample(28)));
        assert_eq!(panel.current.rows.len(), 27);
        assert!(
            panel
                .scene
                .hits
                .iter()
                .any(|h| h.action == Action::Detail(12))
        );
        panel.act(Action::Page(0), [0; 4]);
        panel.tick(now());
        assert_eq!(panel.current.rows.len(), 28);
        panel.prefs.session_key = "B".into();
        panel.rebuild();
        assert!(panel.scene.footer.contains("14 次"));
        panel.open(false);
        let saved = Settings::load(tmp.path());
        assert_eq!(saved.session_key, "B");
        assert_eq!(saved.tab, 2);
    }
}
