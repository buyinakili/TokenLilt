//! DirectWrite and Direct2D draw in DIPs into one opaque, native-DPI buffer.
//! Win32 only blits the completed frame. No bitmap stretching or LCD color fringes.
use super::theme::Palette;
use anyhow::{Result, ensure};
use std::{
    cell::RefCell,
    collections::HashMap,
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr::{null, null_mut},
};
use windows::Win32::Graphics::{
    Direct2D::{Common::*, *},
    DirectWrite::*,
    Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
};
use windows::Win32::{Foundation::RECT as WinRect, Graphics::Gdi::HDC as WinDC};
use windows::core::w;
use windows_numerics::Vector2;
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, GdiPlus as gp},
    },
    core::GUID,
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

#[derive(Clone, Copy)]
pub enum Direction {
    Down,
    Left,
    Right,
}
#[derive(Clone, Copy, Hash, Eq, PartialEq)]
struct Style {
    size: i32,
    bold: bool,
    align: u32,
}
struct Renderer {
    factory: ID2D1Factory,
    write: IDWriteFactory,
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    rounded: ID2D1StrokeStyle,
    formats: HashMap<Style, IDWriteTextFormat>,
    layouts: HashMap<(Style, i32, i32, String), IDWriteTextLayout>,
    error: Option<windows::core::Error>,
}
fn point(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn rect([x, y, w, h]: Box4) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x as f32,
        top: y as f32,
        right: (x + w) as f32,
        bottom: (y + h) as f32,
    }
}
impl Renderer {
    fn new(dc: HDC, w: i32, h: i32, scale: f32) -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                dpiX: 96. * scale,
                dpiY: 96. * scale,
                ..Default::default()
            })?;
            target.BindDC(
                WinDC(dc),
                &WinRect {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: h,
                },
            )?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = target.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
            let rounded = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 2.,
                    ..Default::default()
                },
                None,
            )?;
            Ok(Self {
                factory,
                write,
                target,
                brush,
                rounded,
                formats: HashMap::new(),
                layouts: HashMap::new(),
                error: None,
            })
        }
    }
    fn ink(&self, col: u32) -> &ID2D1SolidColorBrush {
        let ch = |s: u32| ((col >> s) & 255) as f32 / 255.;
        unsafe {
            self.brush.SetColor(&D2D1_COLOR_F {
                r: ch(16),
                g: ch(8),
                b: ch(0),
                a: 1.,
            });
        }
        &self.brush
    }
    // A state change only affects the fill and ink. Reuse the same glyph runs.
    fn layout(
        &mut self,
        s: &str,
        style: Style,
        w: i32,
        h: i32,
    ) -> windows::core::Result<IDWriteTextLayout> {
        let key = (style, w, h, s.to_owned());
        if let Some(v) = self.layouts.get(&key) {
            return Ok(v.clone());
        }
        unsafe {
            let format = match self.formats.entry(style) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    let f = self.write.CreateTextFormat(
                        w!("Segoe UI"),
                        None,
                        if style.bold {
                            DWRITE_FONT_WEIGHT_SEMI_BOLD
                        } else {
                            DWRITE_FONT_WEIGHT_NORMAL
                        },
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        style.size as f32,
                        w!("zh-CN"),
                    )?;
                    f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                    f.SetTextAlignment(match style.align {
                        R => DWRITE_TEXT_ALIGNMENT_TRAILING,
                        C => DWRITE_TEXT_ALIGNMENT_CENTER,
                        _ => DWRITE_TEXT_ALIGNMENT_LEADING,
                    })?;
                    f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                    let ellipsis = self.write.CreateEllipsisTrimmingSign(&f)?;
                    f.SetTrimming(
                        &DWRITE_TRIMMING {
                            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                            ..Default::default()
                        },
                        &ellipsis,
                    )?;
                    e.insert(f)
                }
            };
            let layout = self.write.CreateTextLayout(
                &s.encode_utf16().collect::<Vec<_>>(),
                &*format,
                w as f32,
                h as f32,
            )?;
            if self.layouts.len() >= 512 {
                self.layouts.clear();
            }
            self.layouts.insert(key, layout.clone());
            Ok(layout)
        }
    }
}

pub struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    r: Renderer,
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
        unsafe {
            c.r.target.BeginDraw();
        }
        draw(c);
        unsafe {
            c.r.target.EndDraw(None, None)?;
        }
        if let Some(e) = c.r.error.take() {
            return Err(e.into());
        }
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
            let r = match Renderer::new(dc, w, h, s) {
                Ok(r) => r,
                Err(e) => {
                    SelectObject(dc, old);
                    DeleteDC(dc);
                    DeleteObject(bitmap);
                    return Err(e);
                }
            };
            Ok(Self {
                dc,
                bitmap,
                old,
                r,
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
    pub fn clip(&self, b: Box4) {
        unsafe {
            self.r
                .target
                .PushAxisAlignedClip(&rect(b), D2D1_ANTIALIAS_MODE_ALIASED);
        }
    }
    pub fn restore(&self) {
        unsafe {
            self.r.target.PopAxisAlignedClip();
        }
    }
    pub fn fill(&self, b: Box4, color: u32, radius: i32) {
        if b[2] <= 0 || b[3] <= 0 {
            return;
        }
        let r = &self.r;
        unsafe {
            // Align horizontal and vertical rules to the physical pixel grid.
            if radius == 0 {
                let snap = |n: i32| (n as f32 * self.s).round() / self.s;
                let [x, y, w, h] = b;
                let box_px = D2D_RECT_F {
                    left: snap(x),
                    top: snap(y),
                    right: snap(x + w),
                    bottom: snap(y + h),
                };
                r.target.FillRectangle(&box_px, r.ink(color));
            } else {
                let rad = (radius as f32).min(b[2].min(b[3]) as f32 * 0.5);
                r.target.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect(b),
                        radiusX: rad,
                        radiusY: rad,
                    },
                    r.ink(color),
                );
            }
        }
    }
    pub fn arc(&mut self, b: Box4, start: f32, sweep: f32, color: u32, width: f32) {
        if sweep <= 0. {
            return;
        }
        let [x, y, w, h] = b.map(|i| i as f32);
        let (rx, ry) = (w * 0.5, h * 0.5);
        let at = |a: f32| {
            let (sin, cos) = a.to_radians().sin_cos();
            point(x + rx + rx * cos, y + ry + ry * sin)
        };
        let r = &mut self.r;
        unsafe {
            if sweep >= 359.999 {
                r.target.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: point(x + rx, y + ry),
                        radiusX: rx,
                        radiusY: ry,
                    },
                    r.ink(color),
                    width,
                    None,
                );
                return;
            }
            let draw = || -> windows::core::Result<()> {
                let path = r.factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.BeginFigure(at(start), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: at(start + sweep),
                    size: D2D_SIZE_F {
                        width: rx,
                        height: ry,
                    },
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: if sweep > 180. {
                        D2D1_ARC_SIZE_LARGE
                    } else {
                        D2D1_ARC_SIZE_SMALL
                    },
                    rotationAngle: 0.,
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                r.target.DrawGeometry(&path, r.ink(color), width, None);
                Ok(())
            };
            if let Err(e) = draw() {
                r.error = Some(e);
            }
        }
    }
    pub fn chevron(&self, b: Box4, color: u32, dir: Direction, double: bool) {
        let r = &self.r;
        let [x, y, w, h] = b.map(|v| v as f32);
        let (cx, cy) = (x + w / 2., y + h / 2.);
        let pen = r.ink(color);
        for &offset in if double {
            &[-2.25, 2.25][..]
        } else {
            &[0.][..]
        } {
            let turn = |dx: f32, dy: f32| match dir {
                Direction::Down => point(cx + dx, cy + dy),
                Direction::Left => point(cx + offset - dy, cy + dx),
                Direction::Right => point(cx + offset + dy, cy + dx),
            };
            let mid = turn(0., 1.8);
            for dx in [-3.6, 3.6] {
                unsafe {
                    r.target
                        .DrawLine(turn(dx, -1.8), mid, pen, 1.55, &r.rounded);
                }
            }
        }
    }
    pub fn measure(&mut self, s: &str, size: i32, bold: bool) -> i32 {
        if s.is_empty() {
            return 0;
        }
        let mut m = DWRITE_TEXT_METRICS::default();
        let result = self
            .r
            .layout(
                s,
                Style {
                    size,
                    bold,
                    align: L,
                },
                32768,
                64,
            )
            .and_then(|layout| unsafe { layout.GetMetrics(&mut m) });
        if let Err(e) = result {
            self.r.error = Some(e);
        }
        m.widthIncludingTrailingWhitespace.ceil() as i32
    }
    pub fn text(&mut self, b: Box4, s: &str, size: i32, color: u32, align: u32, bold: bool) {
        if b[2] <= 0 || b[3] <= 0 || s.is_empty() {
            return;
        }
        let r = &mut self.r;
        match r.layout(s, Style { size, bold, align }, b[2], b[3]) {
            Ok(layout) => unsafe {
                r.target.DrawTextLayout(
                    point(b[0] as f32, b[1] as f32),
                    &layout,
                    r.ink(color),
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                );
            },
            Err(e) => r.error = Some(e),
        }
    }
}
