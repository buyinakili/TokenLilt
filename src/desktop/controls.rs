//! Native numeric edit control and anchored, keyboard-navigable choice lists.
use super::{canvas::*, layout::px, scene::*, theme::Palette};
use crate::ipc::wide;
use chrono::{Datelike, Duration as Days, Local, Months, NaiveDate};
use std::{
    cell::Cell,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{EM_SETLIMITTEXT, EM_SETSEL},
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
    core::w,
};
thread_local! {
 static EDIT_COLORS:Cell<(u32,u32)>=const {Cell::new((0,0xffffff))};
}
pub fn edit_color(dc: HDC) -> isize {
    let (text, bg) = EDIT_COLORS.get();
    unsafe {
        SetTextColor(dc, text);
        SetBkColor(dc, bg);
        SetDCBrushColor(dc, bg);
        GetStockObject(DC_BRUSH) as isize
    }
}
pub struct Editor {
    pub hwnd: HWND,
    font: HFONT,
    pub field: Field,
}
impl Drop for Editor {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
            DeleteObject(self.font);
        }
    }
}
impl Editor {
    pub fn new(
        parent: HWND,
        b: Box4,
        scale: f32,
        p: Palette,
        field: Field,
        value: &str,
    ) -> Option<Self> {
        let [x, y, w, h] = b;
        EDIT_COLORS.set((bgr(p.ink), bgr(p.tint(5))));
        unsafe {
            let wnd = CreateWindowExW(
                0,
                w!("EDIT"),
                wide(value).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                px(x + 5, scale),
                px(y + (h - 18) / 2, scale),
                px(w - 10, scale),
                px(20, scale),
                parent,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if wnd.is_null() {
                return None;
            }
            let font = CreateFontW(
                -px(12, scale),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                ANTIALIASED_QUALITY as u32,
                0,
                w!("Segoe UI"),
            );
            SendMessageW(wnd, WM_SETFONT, font as usize, 1);
            SendMessageW(wnd, EM_SETLIMITTEXT, 32, 0);
            SetFocus(wnd);
            SendMessageW(wnd, EM_SETSEL, 0, -1);
            Some(Self {
                hwnd: wnd,
                font,
                field,
            })
        }
    }
    pub fn text(&self) -> String {
        let mut s = [0; 64];
        let size = unsafe { GetWindowTextW(self.hwnd, s.as_mut_ptr(), 64) };
        String::from_utf16_lossy(&s[..size as usize])
            .trim()
            .to_owned()
    }
    pub fn step(&self, up: bool) {
        let val = self.text().parse::<f64>().unwrap_or(0.);
        let unit = if self.field == Field::Rate { 0.01 } else { 1. };
        let value = if up { val + unit } else { val - unit };
        let value = (value.max(0.) * 1e6).round() / 1e6;
        unsafe {
            SetWindowTextW(self.hwnd, wide(&value.to_string()).as_ptr());
            SendMessageW(self.hwnd, EM_SETSEL, 0, -1);
        }
    }
}
fn anchor(b: Box4, w: i32, h: i32, max: i32) -> Box4 {
    let x = b[0].min(494 - w).max(6);
    let mut y = b[1] + b[3] + 3;
    if y + h > max - 4 {
        y = b[1] - h - 3;
    }
    [x, y.clamp(4, (max - 4 - h).max(4)), w, h]
}
pub struct Choices {
    pub kind: List,
    pub area: Box4,
    pub count: usize,
    pub at: usize,
    pub top: usize,
    pub n: usize,
    pub search: String,
    typed: Instant,
}
impl Choices {
    pub fn new(kind: List, b: Box4, h: i32, count: usize, at: usize) -> Self {
        let n = count.min(((h - 20) / 25).clamp(1, 10) as usize);
        let w = match kind {
            List::Session => 366,
            List::Year => 96,
            List::Display => 165,
            _ => 222,
        };
        let area = anchor(b, w, n as i32 * 25 + 8, h);
        Self {
            kind,
            area,
            count,
            at,
            top: at.saturating_sub(n / 2).min(count - n),
            n,
            search: String::new(),
            typed: Instant::now(),
        }
    }
    pub fn hit(&self, pt: (i32, i32)) -> Option<usize> {
        let [x, y, w, _] = self.area;
        if !within([x + 2, y + 4, w - 4, self.n as i32 * 25], pt) {
            return None;
        }
        Some(self.top + ((pt.1 - y - 4) / 25) as usize)
    }
    pub fn scroll(&mut self, d: i32) {
        self.top = (self.top as i32 + d).clamp(0, (self.count - self.n) as i32) as usize;
        self.at = self.at.clamp(self.top, self.top + self.n - 1);
    }
    pub fn step(&mut self, d: i32) {
        self.at = (self.at as i32 + d).clamp(0, self.count as i32 - 1) as usize;
        self.top = self
            .top
            .clamp((self.at + 1).saturating_sub(self.n), self.at);
    }
    pub fn find(&mut self, scene: &Scene, c: char) {
        if self.typed.elapsed() > Duration::from_millis(900) {
            self.search.clear();
        }
        self.typed = Instant::now();
        if c == '\u{8}' {
            self.search.pop();
        } else if !c.is_control() && self.search.len() < 80 {
            self.search.push(c.to_ascii_lowercase());
        }
        if let Some(i) = scene.lists[&self.kind]
            .iter()
            .position(|x| x.1.to_lowercase().contains(&self.search))
        {
            self.at = i;
            self.step(0);
        }
    }
    pub fn draw(&self, c: &mut Canvas, p: Palette, scene: &Scene) {
        let [x, y, w, h] = self.area;
        c.fill(self.area, p.tint(18), 8);
        c.fill(inset(self.area, 1), p.bg, 7);
        for (i, (_, text)) in scene.lists[&self.kind]
            .iter()
            .enumerate()
            .skip(self.top)
            .take(self.n)
        {
            let top = y + 4 + (i - self.top) as i32 * 25;
            if i == self.at {
                c.fill([x + 4, top, w - 9, 25], p.tint(12), 5);
            }
            c.text([x + 11, top, w - 23, 25], text, 12, p.ink, L, false);
        }
        if self.n < self.count {
            let height = (((h - 8) as usize * self.n / self.count) as i32).max(14);
            c.fill(
                [
                    x + w - 6,
                    y + 4 + (h - 8 - height) * self.top as i32 / (self.count - self.n) as i32,
                    4,
                    height,
                ],
                p.tint(43),
                2,
            );
        }
    }
}
pub struct Calendar {
    pub from: bool,
    pub day: NaiveDate,
    pub area: Box4,
}
impl Calendar {
    pub fn new(from: bool, d: NaiveDate, b: Box4, height: i32) -> Self {
        Self {
            from,
            day: d,
            area: anchor(b, 254, 234, height),
        }
    }
    pub fn shift(&mut self, amount: i32) {
        let m = Months::new(amount.unsigned_abs());
        if let Some(t) = if amount < 0 {
            self.day.checked_sub_months(m)
        } else {
            self.day.checked_add_months(m)
        } && (1970..=9998).contains(&t.year())
        {
            self.day = t;
        }
    }
    pub fn days(&mut self, amount: i64) {
        if let Some(d) = self.day.checked_add_signed(Days::days(amount))
            && (1970..=9998).contains(&d.year())
        {
            self.day = d;
        }
    }
    fn cell(&self, i: i32) -> NaiveDate {
        let d = self.day.with_day(1).unwrap();
        d + Days::days((i - d.weekday().num_days_from_monday() as i32) as i64)
    }
    pub fn click(&mut self, pt: (i32, i32)) -> bool {
        let x = pt.0 - self.area[0];
        let y = pt.1 - self.area[1];
        if y < 34 {
            if x < 40 {
                self.shift(-1);
            } else if x > 214 {
                self.shift(1);
            } else if x < 72 {
                self.shift(-12);
            } else if x > 182 {
                self.shift(12);
            }
        } else if y >= 202 {
            self.day = Local::now().date_naive();
            return true;
        } else if (58..202).contains(&y) && (8..246).contains(&x) {
            let d = self.cell((y - 58) / 24 * 7 + (x - 8) / 34);
            if (1970..=9998).contains(&d.year()) {
                self.day = d;
                return true;
            }
        }
        false
    }
    pub fn draw(&self, c: &mut Canvas, p: Palette, mouse: (i32, i32)) {
        let [x, y, _, _] = self.area;
        c.fill(self.area, p.tint(18), 8);
        c.fill(inset(self.area, 1), p.bg, 7);
        for (dx, dir, double) in [
            (5, Direction::Left, false),
            (38, Direction::Left, true),
            (182, Direction::Right, true),
            (215, Direction::Right, false),
        ] {
            c.chevron([x + dx, y + 3, 33, 30], p.tint(88), dir, double);
        }
        c.text(
            [x + 68, y + 3, 118, 30],
            &self.day.format("%Y年%-m月").to_string(),
            13,
            p.ink,
            C,
            true,
        );
        for (i, t) in ["一", "二", "三", "四", "五", "六", "日"]
            .iter()
            .enumerate()
        {
            c.text(
                [x + 8 + i as i32 * 34, y + 34, 34, 24],
                t,
                11,
                p.tint(67),
                C,
                false,
            );
        }
        for i in 0..42 {
            let b = [x + 8 + i % 7 * 34, y + 58 + i / 7 * 24, 34, 24];
            let d = self.cell(i);
            if d == self.day {
                c.fill(b, p.tint(16), 6);
            } else if within(b, mouse) {
                c.fill(b, p.tint(9), 6);
            }
            c.text(
                b,
                &d.day().to_string(),
                12,
                if d.month() == self.day.month() {
                    p.ink
                } else {
                    p.tint(54)
                },
                C,
                false,
            );
        }
        c.text([x + 6, y + 204, 242, 26], "今天", 12, p.accent, C, true);
    }
}
