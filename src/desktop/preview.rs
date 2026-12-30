//! Native smoke test and reference captures from an isolated synthetic profile.
use super::*;
use anyhow::ensure;
use scene::{Action, Field, List};
use serde_json::json;

pub struct Preview {
    dir: PathBuf,
    pub running: bool,
    pub started: Instant,
}
impl Preview {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            running: false,
            started: Instant::now(),
        }
    }
}
impl App {
    pub(super) fn preview_step(&mut self) -> Result<()> {
        let Some(qa) = self.preview.as_ref() else {
            return Ok(());
        };
        let dir = qa.dir.clone();
        unsafe {
            KillTimer(self.windows.pill, QA);
        }
        let original = self.pill;
        render::draw(
            self.windows.pill,
            self.pill,
            self.scale,
            self.palette,
            &self.value,
            Some(&dir.join("mini.png")),
        )?;
        self.toggle(true)?;
        let v = &mut self.view;
        let saved = v.prefs.clone();
        let shoot = |v: &Panel, name: &str| v.draw(Some(&dir.join(format!("{name}.png"))));
        v.prefs = model::Settings::default();
        v.rebuild();
        shoot(v, "stats")?;
        v.wheel(210);
        shoot(v, "scroll")?;
        v.wheel(50000);
        shoot(v, "monthly")?;
        v.act(Action::Rank(1), [0; 4]);
        shoot(v, "sessions")?;
        v.down((368, 19));
        ensure!(v.prefs.tab == 2, "call tab");
        v.motion((-1, -1));
        shoot(v, "calls")?;
        // Render matched label states at fractional and integer DPI settings.
        for pct in [100, 125, 150, 200] {
            let scale = pct as f32 / 100.;
            let size = RECT {
                left: 0,
                top: 0,
                right: px(500, scale),
                bottom: px(540, scale),
            };
            v.resize(size, scale);
            for tab in [1, 2] {
                v.prefs.tab = tab;
                v.rebuild();
                shoot(v, &format!("dpi-{pct}-{tab}"))?;
            }
        }
        v.resize(self.panel, self.scale);
        v.rebuild();
        let mut detail = false;
        let mut pager = false;
        if let Some(hit) = v.scene.hits.iter().find(|h| h.action == Action::Detail(0)) {
            let pt = (125, hit.b[1] + 9);
            v.motion(pt);
            shoot(v, "hint")?;
            v.motion((188, 178));
            shoot(v, "hint-head")?;
            v.motion((56, 140));
            shoot(v, "hint-cache")?;
            if let Some(idx) = v
                .scene
                .hits
                .iter()
                .rposition(|h| matches!(h.action, Action::Detail(_)) && h.b[1] + 15 < v.h - 25)
            {
                let original = std::mem::take(&mut v.scene.hits[idx].tip);
                let tail = original.split_once('\n').map(|x| x.1).unwrap_or(&original);
                v.scene.hits[idx].tip = format!(
                    "{}\n{}",
                    "长标题换行测试 · TokenLilt 悬停提示 ".repeat(12),
                    tail
                );
                v.motion((476, v.scene.hits[idx].b[1] + 9));
                shoot(v, "hint-long")?;
                v.scene.hits[idx].tip = original;
            }
            v.down(pt);
            v.motion((-1, -1));
            detail = v.expanded.is_some();
            shoot(v, "detail")?;
            v.act(Action::Detail(0), [0; 4]);
        }
        if v.scene.max_page > 0 {
            v.wheel(9999);
            if let Some(hit) = v.scene.hits.iter().find(|h| h.action == Action::Page(1)) {
                v.down((hit.b[0] + 4, hit.b[1] + 4 - v.prefs.scroll));
                pager = v.prefs.page == 1;
            }
            v.act(Action::Page(0), [0; 4]);
            v.wheel(-9999);
        }
        v.down((385, 104));
        ensure!(v.choices.is_some(), "session list");
        shoot(v, "filter")?;
        v.key(VK_DOWN);
        v.key(VK_RETURN);
        let session = !v.prefs.session_key.is_empty();
        v.act(Action::Mode(0), [0; 4]);
        shoot(v, "turns")?;
        v.act(Action::Mode(2), [0; 4]);
        shoot(v, "summary")?;
        v.act(Action::Range(6), [0; 4]);
        v.down((25, 140));
        ensure!(v.calendar.is_some(), "calendar");
        shoot(v, "date")?;
        v.key(VK_RETURN);
        v.down((454, 24));
        v.motion((-1, -1));
        ensure!(v.prefs.tab == 3, "settings tab");
        shoot(v, "settings")?;
        v.down((444, 156));
        ensure!(
            v.editor.as_ref().is_some_and(|e| e.field == Field::Factor),
            "edit"
        );
        v.key(VK_UP);
        v.key(VK_RETURN);
        ensure!(v.prefs.multiplier == 2., "multiplier");
        v.down((81, 245));
        ensure!(v.choices.is_some(), "model price dropdown");
        v.key(VK_END);
        v.key(VK_RETURN);
        v.down((385, 290));
        ensure!(!v.prefs.prices.is_empty(), "save");
        v.down((443, 287));
        ensure!(v.prefs.prices.is_empty(), "restore defaults");
        v.wheel(9999);
        shoot(v, "privacy")?;
        ensure!(v.scene.lists.contains_key(&List::Price), "price list");
        for range in 0..=6 {
            for mode in 0..=2 {
                for tab in 1..=3 {
                    v.prefs.tab = tab;
                    v.prefs.range = range;
                    v.prefs.mode = mode;
                    v.rebuild();
                    ensure!(
                        v.scene.hits.iter().all(|h| h.b[0] >= 0
                            && h.b[0] + h.b[2] <= 500
                            && h.b[2] > 0
                            && h.b[3] > 0),
                        "layout outside panel"
                    );
                }
            }
        }
        v.prefs = saved;
        v.rebuild();
        self.toggle(false)?;
        self.toggle(true)?;
        let reopened = self.visible;
        self.toggle(false)?;
        fs::write(
            dir.join("check.json"),
            serde_json::to_vec_pretty(&json!({
               "count":self.view.live.rows.len(),"fail":self.view.live.failed,"fixed":equal(original,self.pill),
               "pager":pager,"detail":detail,"session":session,"reopened":reopened,"closed":!self.visible,
               "quota":self.view.live.quota,"calendar":true,"settings":true,"layouts":63,"scales":[100,125,150,200]
            }))?,
        )?;
        self.closing = true;
        Ok(())
    }
}
