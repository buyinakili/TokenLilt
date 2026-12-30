//! Deterministic WebView2 integration check, isolated from the installed profile.
//! The caller supplies a synthetic CODEX_HOME, as the output includes captures.
use super::*;
pub struct Preview {
    dir: PathBuf,
    step: u8,
    pub complete: bool,
    pub running: bool,
    pub started: Instant,
    initial: RECT,
}
impl Preview {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            step: 0,
            complete: false,
            running: false,
            started: Instant::now(),
            initial: RECT::default(),
        }
    }
}
impl App {
    pub(super) fn preview_step(&mut self) -> Result<()> {
        let Some(qa) = self.preview.as_mut() else {
            return Ok(());
        };
        let dir = qa.dir.clone();
        let step = qa.step;
        qa.step += 1;
        match step {
            0 => {
                qa.initial = self.pill;
                render::draw(
                    self.windows.pill,
                    self.pill,
                    self.scale,
                    self.palette,
                    &self.value,
                    Some(&dir.join("mini.png")),
                )?;
                self.action(self.windows.pill, WM_LBUTTONDOWN, 0)?;
                self.action(self.windows.pill, WM_LBUTTONUP, 0)?;
                ensure!(self.visible, "Opening widget failed");
            }
            1..=8 => {
                let view = ["stats", "calls", "monthly", "settings"][((step - 1) / 2) as usize];
                if step % 2 == 1 {
                    self.view.eval(&format!("window.checkView('{view}')"))?;
                } else {
                    self.view.capture(&dir.join(format!("{view}.png")))?;
                }
            }
            9 => {
                let result = self.view.eval("window.checkAll()")?;
                let mut result: serde_json::Value = serde_json::from_str(&result)?;
                result["noLogo"] = (self
                    .view
                    .eval("document.querySelector('header strong').children.length===0")?
                    == "true")
                    .into();
                result["fixed"] = equal(self.pill, qa.initial).into();
                result["separate"] = (self.pill.bottom <= self.panel.top
                    || self.pill.top >= self.panel.bottom
                    || self.pill.left >= self.panel.right
                    || self.pill.right <= self.panel.left)
                    .into();
                self.toggle(false)?;
                self.toggle(true)?;
                result["reopened"] = self.visible.into();
                self.toggle(false)?;
                result["closed"] = (!self.visible).into();
                fs::write(dir.join("check.json"), serde_json::to_vec_pretty(&result)?)?;
                self.closing = true;
            }
            _ => {}
        }
        Ok(())
    }
}
