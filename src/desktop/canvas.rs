//! UI-thread double buffer. Win32 draws local text, GDI+ draws antialiased curves.
use super::layout::px;
use super::theme::Palette;
use crate::ipc::wide;
use anyhow::{Result, ensure};
use std::{
    cell::RefCell,
    collections::HashMap,
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, GdiPlus as gp},
    },
    core::{GUID, w},
};

pub const L: u32 = DT_LEFT;
pub const R: u32 = DT_RIGHT;
pub const C: u32 = DT_CENTER;
pub type Box4 = [i32; 4];
pub fn within([x, y, w, h]: Box4, (a, b): (i32, i32)) -> bool {
    a >= x && a < x + w && b >= y && b < y + h
}
pub fn inset([x, y, w, h]: Box4, d: i32) -> Box4 {
    [x + d, y + d, w - 2 * d, h - 2 * d]
}
pub fn mix(a: u32, b: u32, pct: u32) -> u32 {
    let mut c = 0xff000000;
    for s in [0, 8, 16] {
        c |= ((((a >> s) & 255) * pct + ((b >> s) & 255) * (100 - pct) + 50) / 100) << s;
    }
    c
}
impl Palette {
    pub fn tint(self, n: u32) -> u32 {
        mix(self.ink, self.bg, n)
    }
    pub fn cache(self) -> u32 {
        mix(self.accent, self.ink, 40)
    }
    pub fn green(self) -> u32 {
        if self.dark { 0xff78d3a4 } else { 0xff0d785a }
    }
    pub fn red(self) -> u32 {
        if self.dark { 0xffff948d } else { 0xffbb3530 }
    }
    pub fn orange(self) -> u32 {
        if self.dark { 0xfff9b970 } else { 0xff995308 }
    }
    pub fn color(self, i: usize) -> u32 {
        [
            self.accent,
            self.cache(),
            self.tint(45),
            self.red(),
            self.green(),
            self.orange(),
            self.tint(67),
        ][i % 7]
    }
}
pub fn bgr(c: u32) -> u32 {
    (c & 255) << 16 | (c & 0xff00) | (c >> 16) & 255
}

pub struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    fonts: HashMap<(i32, bool, bool), HFONT>,
    w: i32,
    h: i32,
    s: f32,
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteDC(self.dc);
            DeleteObject(self.bitmap);
            for &f in self.fonts.values() {
                DeleteObject(f);
            }
        }
    }
}
thread_local! {static BUFFER:RefCell<Option<Canvas>>=const{RefCell::new(None)};}
pub fn paint(hwnd: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        BUFFER.with(|slot| {
            if let Ok(b) = slot.try_borrow()
                && let Some(img) = &*b
            {
                BitBlt(dc, 0, 0, img.w, img.h, img.dc, 0, 0, SRCCOPY);
            }
        });
        EndPaint(hwnd, &ps);
    }
}
pub fn clear() {
    BUFFER.with(|s| s.borrow_mut().take());
}
pub fn frame(
    hwnd: HWND,
    w: i32,
    h: i32,
    scale: f32,
    draw: impl FnOnce(&mut Canvas),
    save: Option<&Path>,
) -> Result<()> {
    BUFFER.with(|slot| -> Result<()> {
        let mut b = slot.borrow_mut();
        if b.as_ref()
            .is_none_or(|c| c.w != w || c.h != h || c.s != scale)
        {
            *b = Some(Canvas::new(hwnd, w, h, scale)?);
        }
        let c = b.as_mut().unwrap();
        draw(c);
        if let Some(path) = save {
            c.save(path)?;
        }
        Ok(())
    })?;
    unsafe {
        InvalidateRect(hwnd, null(), 0);
        UpdateWindow(hwnd);
    }
    Ok(())
}
impl Canvas {
    fn new(hwnd: HWND, w: i32, h: i32, s: f32) -> Result<Self> {
        unsafe {
            let screen = GetDC(hwnd);
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, w, h);
            ReleaseDC(hwnd, screen);
            if dc.is_null() || bitmap.is_null() {
                DeleteObject(bitmap);
                DeleteDC(dc);
                anyhow::bail!("Could not allocate panel buffer");
            }
            let old = SelectObject(dc, bitmap);
            SetBkMode(dc, TRANSPARENT as i32);
            Ok(Self {
                dc,
                bitmap,
                old,
                fonts: HashMap::new(),
                w,
                h,
                s,
            })
        }
    }
    fn save(&self, path: &Path) -> Result<()> {
        let mut image = null_mut();
        let png = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
        let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        unsafe {
            SelectObject(self.dc, self.old);
            let result = gp::GdipCreateBitmapFromHBITMAP(self.bitmap, null_mut(), &mut image);
            SelectObject(self.dc, self.bitmap);
            ensure!(result == 0, "Could not capture panel");
            let result = gp::GdipSaveImageToFile(image.cast(), name.as_ptr(), &png, null());
            gp::GdipDisposeImage(image.cast());
            ensure!(result == 0, "Could not write preview");
        }
        Ok(())
    }
    pub fn rect(&self, [x, y, w, h]: Box4) -> RECT {
        RECT {
            left: px(x, self.s),
            top: px(y, self.s),
            right: px(x + w, self.s),
            bottom: px(y + h, self.s),
        }
    }
    pub fn clip(&self, b: Box4) -> i32 {
        let r = self.rect(b);
        unsafe {
            let i = SaveDC(self.dc);
            IntersectClipRect(self.dc, r.left, r.top, r.right, r.bottom);
            i
        }
    }
    pub fn restore(&self, i: i32) {
        unsafe {
            RestoreDC(self.dc, i);
        }
    }
    pub fn fill(&self, b: Box4, color: u32, radius: i32) {
        let r = self.rect(b);
        if b[2] <= 0 || b[3] <= 0 {
            return;
        }
        unsafe {
            let brush = CreateSolidBrush(bgr(color));
            if radius == 0 {
                FillRect(self.dc, &r, brush);
            } else {
                let d = px(2 * radius, self.s);
                let region = CreateRoundRectRgn(r.left, r.top, r.right + 1, r.bottom + 1, d, d);
                FillRgn(self.dc, region, brush);
                DeleteObject(region);
            }
            DeleteObject(brush);
        }
    }
    pub fn arc(&self, b: Box4, start: f32, sweep: f32, color: u32, width: f32) {
        if sweep <= 0. {
            return;
        }
        let mut g = null_mut();
        let mut pen = null_mut();
        unsafe {
            if gp::GdipCreateFromHDC(self.dc, &mut g) != 0 {
                return;
            }
            gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias);
            gp::GdipSetPixelOffsetMode(g, gp::PixelOffsetModeHalf);
            if gp::GdipCreatePen1(color, width * self.s, gp::UnitPixel, &mut pen) == 0 {
                let [x, y, w, h] = b.map(|v| v as f32 * self.s);
                gp::GdipDrawArc(g, pen, x, y, w, h, start, sweep.min(360.));
                gp::GdipDeletePen(pen);
            }
            gp::GdipDeleteGraphics(g);
        }
    }
    fn font(&mut self, size: i32, bold: bool, text: &str) {
        let h = px(size, self.s);
        unsafe {
            let cjk = text.chars().any(|c| c >= '\u{3000}');
            let font = *self.fonts.entry((h, bold, cjk)).or_insert_with(|| {
                CreateFontW(
                    -h,
                    0,
                    0,
                    0,
                    if bold && cjk {
                        700
                    } else if bold {
                        600
                    } else {
                        400
                    },
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    0,
                    0,
                    CLEARTYPE_QUALITY as u32,
                    0,
                    if cjk {
                        w!("Microsoft YaHei UI")
                    } else if bold {
                        w!("Segoe UI Semibold")
                    } else {
                        w!("Segoe UI")
                    },
                )
            });
            SelectObject(self.dc, font);
        }
    }
    pub fn measure(&mut self, s: &str, size: i32, bold: bool) -> i32 {
        self.font(size, bold, s);
        let mut r = RECT::default();
        unsafe {
            DrawTextW(
                self.dc,
                wide(s).as_ptr(),
                -1,
                &mut r,
                DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
        (r.right as f32 / self.s).ceil() as i32
    }
    pub fn text(&mut self, b: Box4, s: &str, size: i32, color: u32, align: u32, bold: bool) {
        if b[2] <= 0 || b[3] <= 0 || s.is_empty() {
            return;
        }
        self.font(size, bold, s);
        let mut r = self.rect(b);
        unsafe {
            SetTextColor(self.dc, bgr(color));
            DrawTextW(
                self.dc,
                wide(s).as_ptr(),
                -1,
                &mut r,
                DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | align,
            );
        }
    }
}
