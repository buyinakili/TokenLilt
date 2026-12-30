mod canvas;
mod controls;
mod layout;
mod model;
mod native;
mod panel;
mod preview;
mod render;
mod scene;
mod theme;
mod views;
mod worker;

use crate::ipc::{self, Handle};
use anyhow::Result;
use layout::*;
use native::*;
use panel::{Command, Panel};
use render::Display;
use std::{
    fs,
    path::{Path, PathBuf},
    ptr::null_mut,
    time::{Duration, Instant},
};
use theme::Palette;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{
        Controls::WM_MOUSELEAVE, HiDpi::*, Input::KeyboardAndMouse::*, Shell::NIM_ADD,
        WindowsAndMessaging::*,
    },
};
use worker::Worker;

struct Drag {
    from: POINT,
    origin: POINT,
    moved: bool,
}

struct App {
    // Drop the worker and input fields before the native windows.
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
    visible: bool,
    hovered: bool,
    closing: bool,
    failed: bool,
    warned: bool,
    checked_theme: Instant,
    shown: Instant,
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

pub fn run(home: PathBuf, data: PathBuf, preview: Option<PathBuf>) -> Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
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
    let mut view = Panel::new(windows.panel, &data, palette);
    view.resize(panel, scale);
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

        visible: false,
        hovered: false,

        closing: false,
        failed: false,
        warned: false,
        checked_theme: now,
        shown: now,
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

            let edit = self
                .view
                .editor
                .as_ref()
                .is_some_and(|e| e.hwnd == msg.hwnd);
            if self.visible
                && (edit || msg.hwnd == self.windows.panel || msg.hwnd == self.windows.pill)
            {
                let key = msg.wParam as u16;
                if msg.message == WM_KEYDOWN
                    && (!edit || matches!(key, VK_TAB | VK_ESCAPE | VK_RETURN | VK_UP | VK_DOWN))
                {
                    if self.view.choices.is_some()
                        && !matches!(
                            key,
                            VK_RETURN
                                | VK_SPACE
                                | VK_ESCAPE
                                | VK_UP
                                | VK_DOWN
                                | VK_PRIOR
                                | VK_NEXT
                                | VK_TAB
                                | VK_HOME
                                | VK_END
                        )
                    {
                        unsafe {
                            TranslateMessage(&msg);
                        }
                    }
                    let command = self.view.key(key);
                    self.command(command)?;
                    continue;
                }
                if !edit
                    && msg.message == WM_CHAR
                    && let Some(ch) = char::from_u32(msg.wParam as u32)
                {
                    self.view.char_input(ch);
                    self.view.draw(None)?;
                    continue;
                }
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
        if self.visible {
            self.view.open(false);
        }
        Ok(())
    }

    fn update_pill(&mut self) -> Result<()> {
        let (val, text) = self.view.pill();
        self.windows.update_title(&text);
        if self.value != val {
            self.value = val;
            self.reposition(true)?;
        }
        Ok(())
    }
    fn deliver(&mut self) -> Result<()> {
        while let Some(p) = self.worker.next() {
            if p.cache_issue && !self.warned {
                let _ = fs::write(
                    self.data.join("index-warning.log"),
                    "Index unavailable or repaired.",
                );
                self.warned = true;
            }
            let loaded = p.snapshot.as_ref().is_some_and(|v| !v.loading);
            if p.snapshot.is_none() {
                self.health = None;
            }
            self.view.receive(p.snapshot);
            self.update_pill()?;
            self.view.draw(None)?;
            if loaded {
                if let Some(qa) = &mut self.preview {
                    if !qa.running {
                        qa.running = true;
                        unsafe {
                            SetTimer(self.windows.pill, QA, 120, None);
                        }
                    }
                } else if self.health.is_none() {
                    self.health = Some(Handle::event(&format!(
                        "{}.Ready",
                        ipc::installation_event()?
                    ))?);
                }
            }
        }
        Ok(())
    }
    fn command(&mut self, c: Command) -> Result<()> {
        match c {
            Command::Close => return self.toggle(false),
            Command::Exit => self.closing = true,
            Command::Refresh => {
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
            _ => {}
        }
        self.update_pill()?;
        self.view.draw(None)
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
            self.view.resize(r, s);
            if self.visible {
                self.view.draw(None)?;
            }
        }
        self.pill = p;
        self.panel = r;
        self.scale = s;
        Ok(())
    }
    fn toggle(&mut self, visible: bool) -> Result<()> {
        self.visible = visible;

        if visible {
            self.reposition(false)?;
            self.shown = Instant::now();
        }
        self.view.open(visible);
        self.view.draw(None)?;
        self.windows.show_panel(visible);
        self.update_pill()
    }
    fn outside(&mut self) -> Result<()> {
        if !self.visible || self.drag.is_some() || self.preview.is_some() {
            return Ok(());
        }
        let p = cursor();
        let focused = self.windows.focused();
        if (!focused && self.shown.elapsed() > Duration::from_millis(160))
            || (button_down() && !contains(self.pill, p) && !contains(self.panel, p))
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
        if !pill && self.visible {
            let pt = self.view.pointer(lparam);
            match msg {
                WM_MOUSEMOVE => {
                    track_leave(hwnd);
                    if self.view.motion(pt) {
                        self.view.draw(None)?;
                    }
                    return Ok(());
                }
                WM_MOUSELEAVE => {
                    if self.view.motion((-1, -1)) {
                        self.view.draw(None)?;
                    }
                    return Ok(());
                }
                WM_LBUTTONDOWN => {
                    let c = self.view.down(pt);
                    return self.command(c);
                }
                WM_LBUTTONUP | WM_CAPTURECHANGED => {
                    self.view.up();
                    return Ok(());
                }
                WM_MOUSEWHEEL => {
                    let d = -((lparam >> 16) as i16 as i32) * 72 / 120;
                    self.view.wheel(d);
                    return self.command(Command::None);
                }
                _ => {}
            }
        }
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
                self.view.palette = palette;
                if self.visible {
                    self.view.rebuild();
                    self.view.draw(None)?;
                }
                self.reposition(true)?;
            }
        }
        if self.view.tick(model::now()) {
            self.view.draw(None)?;
        }
        self.update_pill()?;
        self.deliver()?;
        if self.worker.stopped() && !self.failed {
            self.failed = true;
            self.health = None;
            self.view.receive(None);
            self.view.draw(None)?;
        }
        Ok(())
    }
}
