mod layout;
mod native;
mod preview;
mod render;
mod theme;
mod webview;
mod worker;

use crate::ipc::{self, Handle};
use anyhow::{Result, ensure};
use layout::*;
use native::*;
use render::Display;
use std::{
    fs,
    path::{Path, PathBuf},
    ptr::null_mut,
    time::{Duration, Instant},
};
use theme::Palette;
use webview::Panel;
use windows::Win32::{
    Foundation::HWND as WebHwnd,
    System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{
        Controls::WM_MOUSELEAVE, HiDpi::*, Input::KeyboardAndMouse::*, Shell::NIM_ADD,
        WindowsAndMessaging::*,
    },
};
use worker::Worker;

struct Com;
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
struct Drag {
    from: POINT,
    origin: POINT,
    moved: bool,
}

struct App {
    // Drop the worker and controller before the native windows.
    worker: Worker,
    view: Panel,
    windows: Windows,
    home: PathBuf,
    data: PathBuf,
    preview: Option<preview::Preview>,
    stop: Option<(Handle, Handle)>,
    health: Option<Handle>,
    palette: Palette,
    value: Display,
    anchor: POINT,
    scale: f32,
    pill: RECT,
    panel: RECT,
    drag: Option<Drag>,
    ready: bool,
    visible: bool,
    hovered: bool,
    choosing: bool,
    closing: bool,
    failed: bool,
    warned: bool,
    checked_theme: Instant,
    shown: Instant,
    delivered: u64,
}

fn saved_position(data: &Path) -> Option<POINT> {
    let p = fs::read_to_string(data.join("position")).ok()?;
    let (x, y) = p.trim().split_once(',')?;
    Some(point(x.parse().ok()?, y.parse().ok()?))
}
fn scale_at(p: POINT) -> f32 {
    unsafe {
        let mut dpi = 96;
        let mut vertical = 96;
        if GetDpiForMonitor(
            MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST),
            MDT_EFFECTIVE_DPI,
            &mut dpi,
            &mut vertical,
        ) < 0
        {
            dpi = GetDpiForSystem().max(96);
        }
        (dpi as f32 / 96.).clamp(0.75, 5.0)
    }
}

pub fn run(home: PathBuf, data: PathBuf, ui: PathBuf, preview: Option<PathBuf>) -> Result<()> {
    ensure!(
        ["index.html", "style.css", "app.js"]
            .iter()
            .all(|p| ui.join(p).is_file()),
        "Missing UI files"
    );
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let _com = Com;
    let _gdi = render::Gdi::start()?;
    let qa = preview.is_some();
    let stop = if qa {
        None
    } else {
        Some((
            Handle::event(ipc::STOP_WIDGET)?,
            Handle::event(&ipc::installation_event()?)?,
        ))
    };
    let mut anchor = saved_position(&data).unwrap_or_else(|| initial(scale_at(point(0, 0))));
    let scale = if qa { 1. } else { scale_at(anchor) };
    if qa {
        anchor = initial(1.);
    }
    let palette = Palette::load(&home).unwrap_or_else(|| Palette::parse("", true));
    let windows = Windows::new(qa)?;
    let worker = Worker::start(home.clone(), data.clone(), windows.pill, DATA)?;
    let value = Display::Single("—".to_owned(), None);
    let (pill, panel) = place(work_area(anchor), anchor, scale, value.width());
    windows.set_panel_rect(panel, px(22, scale));
    render::draw(windows.pill, pill, scale, palette, &value, None)?;
    unsafe {
        ShowWindow(windows.pill, SW_SHOWNOACTIVATE);
    }
    let view = Panel::new(
        WebHwnd(windows.panel),
        &data.join("WebView"),
        &ui,
        WEB,
        palette.bg,
    )?;
    view.bounds(width(panel), height(panel));
    let now = Instant::now();
    let mut app = App {
        worker,
        view,
        windows,
        home,
        data,
        preview: preview.map(preview::Preview::new),
        stop,
        health: None,
        palette,
        value,
        anchor: point(pill.left, pill.top),
        scale,
        pill,
        panel,
        drag: None,
        ready: false,
        visible: false,
        hovered: false,
        choosing: false,
        closing: false,
        failed: false,
        warned: false,
        checked_theme: now,
        shown: now,
        delivered: 0,
    };
    app.run()
}

impl App {
    fn run(&mut self) -> Result<()> {
        let mut msg = MSG::default();
        while !self.closing {
            let r = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
            if r <= 0 {
                break;
            }
            if msg.hwnd == self.windows.pill || msg.hwnd == self.windows.panel {
                match msg.message {
                    ACTION => {
                        self.action(msg.hwnd, msg.wParam as u32, msg.lParam)?;
                        continue;
                    }
                    RESTORE_TRAY => {
                        self.windows.tray(NIM_ADD);
                        continue;
                    }
                    WEB => {
                        self.web_messages()?;
                        continue;
                    }
                    DATA => {
                        self.deliver()?;
                        continue;
                    }
                    WM_TIMER => {
                        match msg.wParam {
                            PERIODIC => self.check()?,
                            OUTSIDE => self.outside()?,
                            QA => self.preview_step()?,
                            _ => {}
                        }
                        continue;
                    }
                    _ => {}
                }
            }
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        Ok(())
    }

    fn post(&self, s: &str) -> Result<()> {
        if self.ready {
            self.view.post(s)?;
        }
        Ok(())
    }
    fn deliver(&mut self) -> Result<()> {
        if !self.ready {
            return Ok(());
        }
        while let Some(p) = self.worker.next() {
            if p.cache_issue && !self.warned {
                let _ = fs::write(
                    self.data.join("index-warning.log"),
                    "Index unavailable or repaired. Check directory permissions and available space.",
                );
                self.warned = true;
            }
            self.view.json(&p.json)?;
            if !p.loading
                && let Some(qa) = &mut self.preview
            {
                qa.complete = true;
            }
        }
        Ok(())
    }
    fn web_messages(&mut self) -> Result<()> {
        while let Ok(msg) = self.view.messages.try_recv() {
            match msg.as_str() {
                "ready" => {
                    if self.ready {
                        self.worker.refresh();
                    }
                    self.ready = true;
                    self.view.post(&self.palette.message())?;
                    if self.visible {
                        self.view.post("open")?;
                    }
                    self.deliver()?;
                }
                "refresh" => {
                    if self.worker.stopped() {
                        self.worker = Worker::start(
                            self.home.clone(),
                            self.data.clone(),
                            self.windows.pill,
                            DATA,
                        )?;
                        self.failed = false;
                    } else {
                        self.worker.refresh();
                    }
                }
                "open" => self.toggle(true)?,
                "close" => self.toggle(false)?,
                "exit" => self.closing = true,
                "choosing" => self.choosing = true,
                "done" => self.choosing = false,
                "menu" => self.menu()?,
                _ => {
                    if let Some(s) = msg.strip_prefix("title:") {
                        self.windows.update_title(s);
                    } else if let Some(s) = msg.strip_prefix("applied:") {
                        self.delivered = s.parse().unwrap_or_default();
                        if let Some(qa) = &mut self.preview {
                            if qa.complete && !qa.running {
                                qa.running = true;
                                unsafe {
                                    SetTimer(self.windows.pill, QA, 350, None);
                                }
                            }
                        } else if self.health.is_none() && self.delivered != 0 {
                            self.health = Some(Handle::event(&format!(
                                "{}.Ready",
                                ipc::installation_event()?
                            ))?);
                        }
                    } else if msg.starts_with("err:") {
                        self.health = None;
                        if self.preview.is_some() {
                            anyhow::bail!("Webview error: {msg}");
                        }
                        // Don't write user or session text from a JavaScript error to disk.
                        let _ = fs::write(self.data.join("status.log"), "Interface script error.");
                    } else if let Some(value) = Display::from_message(&msg)
                        && value != self.value
                    {
                        self.value = value;
                        self.reposition(true)?;
                    }
                }
            }
        }
        Ok(())
    }
    fn reposition(&mut self, repaint: bool) -> Result<()> {
        let s = if self.preview.is_some() {
            1.
        } else {
            scale_at(self.anchor)
        };
        let (p, r) = place(work_area(self.anchor), self.anchor, s, self.value.width());
        self.anchor = point(p.left, p.top);
        if repaint || s != self.scale || width(p) != width(self.pill) {
            render::draw(self.windows.pill, p, s, self.palette, &self.value, None)?;
        } else if !equal(p, self.pill) {
            unsafe {
                SetWindowPos(
                    self.windows.pill,
                    HWND_TOPMOST,
                    p.left,
                    p.top,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
        if !equal(r, self.panel) || s != self.scale {
            self.windows.set_panel_rect(r, px(22, s));
            self.view.bounds(width(r), height(r));
        }
        self.pill = p;
        self.panel = r;
        self.scale = s;
        Ok(())
    }
    fn toggle(&mut self, visible: bool) -> Result<()> {
        self.visible = visible;
        self.choosing = false;
        if visible {
            self.reposition(false)?;
            self.shown = Instant::now();
        }
        self.windows.show_panel(visible);
        if visible {
            self.view.focus();
        }
        self.post(if visible { "open" } else { "close" })
    }
    fn outside(&mut self) -> Result<()> {
        if !self.visible || self.drag.is_some() || self.preview.is_some() {
            return Ok(());
        }
        let p = cursor();
        let focused = self.windows.focused();
        if (!focused && self.shown.elapsed() > Duration::from_millis(160))
            || (button_down()
                && !(self.choosing && focused)
                && !contains(self.pill, p)
                && !contains(self.panel, p))
        {
            self.toggle(false)?;
        }
        Ok(())
    }
    fn save_position(&self) {
        if self.preview.is_none() {
            let _ = fs::write(
                self.data.join("position"),
                format!("{},{}", self.anchor.x, self.anchor.y),
            );
        }
    }
    fn menu(&mut self) -> Result<()> {
        match self.windows.menu() {
            1 => self.toggle(!self.visible)?,
            2 => {
                self.toggle(false)?;
                self.anchor = initial(scale_at(point(0, 0)));
                self.reposition(false)?;
                self.save_position();
            }
            3 => self.closing = true,
            _ => {}
        }
        Ok(())
    }
    fn action(&mut self, hwnd: HWND, msg: u32, lparam: LPARAM) -> Result<()> {
        let pill = hwnd == self.windows.pill;
        match msg {
            WM_CLOSE if pill => self.closing = true,
            WM_CLOSE | WM_KEYDOWN => self.toggle(false)?,
            WM_DISPLAYCHANGE | WM_DPICHANGED => self.reposition(false)?,
            WM_LBUTTONDOWN if pill => {
                self.drag = Some(Drag {
                    from: cursor(),
                    origin: self.anchor,
                    moved: false,
                });
                unsafe {
                    SetCapture(hwnd);
                }
            }
            WM_MOUSEMOVE if pill => {
                if let Some(drag) = &mut self.drag {
                    let p = cursor();
                    let dx = p.x - drag.from.x;
                    let dy = p.y - drag.from.y;
                    if drag.moved || dx.abs().max(dy.abs()) >= px(3, self.scale) {
                        drag.moved = true;
                        self.anchor = point(drag.origin.x + dx, drag.origin.y + dy);
                        self.reposition(false)?;
                    }
                } else if !self.hovered {
                    track_leave(hwnd);
                    self.hovered = true;
                    if !self.visible {
                        self.post("prepare")?;
                    }
                }
            }
            WM_MOUSELEAVE => self.hovered = false,
            WM_LBUTTONUP if pill => {
                if let Some(drag) = self.drag.take() {
                    unsafe {
                        ReleaseCapture();
                    }
                    if drag.moved {
                        self.save_position();
                        if self.visible {
                            self.windows.show_panel(true);
                            self.view.focus();
                        }
                    } else {
                        self.toggle(!self.visible)?;
                    }
                }
            }
            WM_CAPTURECHANGED => self.drag = None,
            WM_RBUTTONUP => self.menu()?,
            TRAY => match lparam as u32 {
                WM_LBUTTONUP => self.toggle(!self.visible)?,
                WM_RBUTTONUP => self.menu()?,
                _ => {}
            },
            _ => {}
        }
        Ok(())
    }
    fn check(&mut self) -> Result<()> {
        if self
            .stop
            .as_ref()
            .is_some_and(|(a, b)| a.wait(0) || b.wait(0))
        {
            self.closing = true;
            return Ok(());
        }
        if self.preview.is_none() {
            self.windows.pin();
            if fs::remove_file(self.data.join("show")).is_ok() {
                self.toggle(true)?;
            }
        } else if let Some(qa) = &self.preview
            && qa.started.elapsed() > Duration::from_secs(60)
        {
            anyhow::bail!("Preview timed out");
        }
        if self.checked_theme.elapsed() >= Duration::from_millis(1400) {
            self.checked_theme = Instant::now();
            if let Some(palette) = Palette::load(&self.home)
                && palette != self.palette
            {
                self.palette = palette;
                self.view.background(palette.bg);
                self.post(&palette.message())?;
                self.reposition(true)?;
            }
        }
        self.web_messages()?;
        self.deliver()?;
        if self.worker.stopped() && !self.failed {
            self.failed = true;
            self.health = None;
            self.post("error")?;
        }
        Ok(())
    }
}
