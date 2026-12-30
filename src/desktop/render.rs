//! Alpha-composited GDI+ pill. The geometry, colors and typography mirror the 1.x widget.
use super::theme::Palette;
use crate::ipc::wide;
use anyhow::{Result, ensure};
use std::result::Result::Ok;
use std::{
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, GdiPlus::*},
        UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow},
    },
    core::{GUID, w},
};

// All GDI+ handles are scoped to the UI thread and released in reverse order.
macro_rules! handle {
    ($kind:ident,$ty:ty,$close:ident) => {
        struct $kind(*mut $ty);
        impl Drop for $kind {
            fn drop(&mut self) {
                unsafe {
                    $close(self.0.cast());
                }
            }
        }
    };
}
handle!(PathHandle, GpPath, GdipDeletePath);
handle!(Brush, GpSolidFill, GdipDeleteBrush);
handle!(Pen, GpPen, GdipDeletePen);
handle!(Font, GpFont, GdipDeleteFont);
handle!(Family, GpFontFamily, GdipDeleteFontFamily);
handle!(Format, GpStringFormat, GdipDeleteStringFormat);
handle!(Graphics, GpGraphics, GdipDeleteGraphics);
handle!(Bitmap, GpBitmap, GdipDisposeImage);

fn check(code: Status) -> Result<()> {
    ensure!(code == 0, "GDI+ status {code}");
    Ok(())
}
pub struct Gdi(usize);
impl Gdi {
    pub fn start() -> Result<Self> {
        let mut token = 0;
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        unsafe {
            check(GdiplusStartup(&mut token, &input, null_mut()))?;
        }
        Ok(Self(token))
    }
}
impl Drop for Gdi {
    fn drop(&mut self) {
        unsafe {
            GdiplusShutdown(self.0);
        }
    }
}

#[derive(PartialEq, Debug, Clone)]
pub enum Display {
    Single(String, Option<f32>),
    Dual([f32; 2]),
}
fn percent(s: &str) -> Option<f32> {
    s.parse::<f32>().ok().filter(|n| (0.0..=100.0).contains(n))
}
impl Display {
    pub fn from_message(msg: &str) -> Option<Self> {
        if let Some(s) = msg.strip_prefix("dual:") {
            let (a, b) = s.split_once(',')?;
            Some(Self::Dual([percent(a)?, percent(b)?]))
        } else {
            let s = msg
                .strip_prefix("quota:")
                .or_else(|| msg.strip_prefix("usage:"))?;
            if s.chars().count() > 12 {
                return None;
            }
            let rem = if msg.starts_with("quota:") {
                s.strip_suffix('%').and_then(percent)
            } else {
                None
            };
            Some(Self::Single(s.to_owned(), rem))
        }
    }
    pub fn width(&self) -> i32 {
        match self {
            Self::Dual(_) => 110,
            _ => 72,
        }
    }
}

fn fill(color: u32) -> Result<Brush> {
    let mut ptr = null_mut();
    unsafe {
        check(GdipCreateSolidFill(color, &mut ptr))?;
    }
    Ok(Brush(ptr))
}

struct Canvas {
    g: Graphics,
    height: f32,
    scale: f32,
    palette: Palette,
}
impl Canvas {
    fn arc(
        &self,
        circle: (f32, f32, f32),
        start: f32,
        sweep: f32,
        color: u32,
        width: f32,
    ) -> Result<()> {
        if sweep == 0. {
            return Ok(());
        }
        let (x, y, d) = circle;
        let mut pen = null_mut();
        unsafe {
            check(GdipCreatePen1(
                color,
                width * self.scale,
                UnitPixel,
                &mut pen,
            ))?;
            let pen = Pen(pen);
            check(GdipSetPenStartCap(pen.0, LineCapRound))?;
            check(GdipSetPenEndCap(pen.0, LineCapRound))?;
            check(GdipDrawArc(self.g.0, pen.0, x, y, d, d, start, sweep))
        }
    }
    fn label(&self, value: &str, x: f32, alignment: StringAlignment, size: f32) -> Result<()> {
        let brush = fill(self.palette.ink)?;
        let mut family = null_mut();
        let mut font = null_mut();
        let mut format = null_mut();
        unsafe {
            if GdipCreateFontFamilyFromName(w!("Segoe UI Semibold"), null_mut(), &mut family) != 0 {
                check(GdipCreateFontFamilyFromName(
                    w!("Segoe UI"),
                    null_mut(),
                    &mut family,
                ))?;
            }
            let family = Family(family);
            check(GdipCreateFont(
                family.0,
                size * self.scale,
                FontStyleRegular,
                UnitPixel,
                &mut font,
            ))?;
            let font = Font(font);
            check(GdipStringFormatGetGenericTypographic(&mut format))?;
            let format = Format(format);
            check(GdipSetStringFormatAlign(format.0, alignment))?;
            check(GdipSetStringFormatLineAlign(
                format.0,
                StringAlignmentCenter,
            ))?;
            let rect = RectF {
                X: x,
                Y: self.height / 2.,
                Width: 0.,
                Height: 0.,
            };
            check(GdipDrawString(
                self.g.0,
                wide(value).as_ptr(),
                -1,
                font.0,
                &rect,
                format.0,
                brush.0.cast(),
            ))
        }
    }
    fn paint(&self, width: f32, value: &Display) -> Result<()> {
        let h = self.height;
        let bg = fill(self.palette.bg)?;
        let mut shape = null_mut();
        unsafe {
            check(GdipSetSmoothingMode(self.g.0, SmoothingModeAntiAlias))?;
            check(GdipSetPixelOffsetMode(self.g.0, PixelOffsetModeHalf))?;
            check(GdipSetTextRenderingHint(
                self.g.0,
                TextRenderingHintAntiAliasGridFit,
            ))?;
            check(GdipCreatePath(FillModeAlternate, &mut shape))?;
            let shape = PathHandle(shape);
            check(GdipAddPathArc(shape.0, 0., 0., h, h, 90., 180.))?;
            check(GdipAddPathArc(shape.0, width - h, 0., h, h, 270., 180.))?;
            check(GdipClosePathFigure(shape.0))?;
            check(GdipFillPath(self.g.0, bg.0.cast(), shape.0))?;
        }
        let s = self.scale;
        let cx = width / 2.;
        match value {
            Display::Dual(values) => {
                let r = 9.75 * s;
                let circle = (cx - r, h / 2. - r, r * 2.);
                for (i, &n) in values.iter().enumerate() {
                    let dir = if i == 0 { 1. } else { -1. };
                    let color = if n <= 10. {
                        0xfff6625a
                    } else if i == 0 {
                        self.palette.accent
                    } else {
                        self.palette.ink
                    };
                    self.arc(circle, 90. + dir * 14., dir * 152., self.palette.track, 2.6)?;
                    self.arc(circle, 90. + dir * 14., dir * 152. * n / 100., color, 2.6)?;
                    let alignment = if i == 0 {
                        StringAlignmentFar
                    } else {
                        StringAlignmentNear
                    };
                    self.label(&format!("{n}%"), cx - dir * 16. * s, alignment, 12.)?;
                }
            }
            Display::Single(text, remaining) => {
                let circle = (7. * s, (h - 17. * s) / 2., 17. * s);
                self.arc(circle, -90., 360., self.palette.track, 2.35)?;
                if let Some(n) = remaining {
                    let color = if *n <= 10. {
                        0xffff6669
                    } else if *n <= 25. {
                        0xffffb55c
                    } else {
                        self.palette.accent
                    };
                    self.arc(circle, -90., n * 3.6, color, 2.35)?;
                }
                let size = match text.chars().count() {
                    0..=4 => 13.,
                    5 => 11.,
                    _ => 9.,
                };
                self.label(text, cx + 10. * s, StringAlignmentCenter, size)?;
            }
        }
        Ok(())
    }
}

pub fn draw(
    hwnd: HWND,
    rect: RECT,
    scale: f32,
    palette: Palette,
    value: &Display,
    save: Option<&Path>,
) -> Result<()> {
    const PARGB: i32 =
        (11 | 32 << 8 | PixelFormatGDI | PixelFormatAlpha | PixelFormatPAlpha) as i32;
    let size = SIZE {
        cx: rect.right - rect.left,
        cy: rect.bottom - rect.top,
    };
    let pos = POINT {
        x: rect.left,
        y: rect.top,
    };
    let mut bitmap = null_mut();
    let mut graphics = null_mut();
    unsafe {
        check(GdipCreateBitmapFromScan0(
            size.cx,
            size.cy,
            0,
            PARGB,
            null(),
            &mut bitmap,
        ))?;
        let image = Bitmap(bitmap);
        check(GdipGetImageGraphicsContext(image.0.cast(), &mut graphics))?;
        let canvas = Canvas {
            g: Graphics(graphics),
            height: size.cy as f32,
            scale,
            palette,
        };
        canvas.paint(size.cx as f32, value)?;
        drop(canvas);
        if let Some(path) = save {
            let png = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
            let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            check(GdipSaveImageToFile(
                image.0.cast(),
                name.as_ptr(),
                &png,
                null(),
            ))?;
        }
        let mut hbm = null_mut();
        check(GdipCreateHBITMAPFromBitmap(image.0, &mut hbm, 0))?;
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            DeleteObject(hbm);
            anyhow::bail!("No desktop device context");
        }
        let old = SelectObject(dc, hbm);
        let blend = BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: 1,
        };
        let ok = UpdateLayeredWindow(
            hwnd,
            null_mut(),
            &pos,
            &size,
            dc,
            &POINT::default(),
            0,
            &blend,
            ULW_ALPHA,
        );
        SelectObject(dc, old);
        DeleteObject(hbm);
        DeleteDC(dc);
        ensure!(ok != 0, "UpdateLayeredWindow failed");
    }
    Ok(())
}

#[test]
fn limits_are_bounded() {
    assert_eq!(
        Display::from_message("dual:82,37"),
        Some(Display::Dual([82., 37.]))
    );
    assert_eq!(
        Display::from_message("quota:98%"),
        Some(Display::Single("98%".into(), Some(98.)))
    );
    for v in ["dual:NaN,42", "dual:1,101", "dual:-1,0", "dual:4,1,0"] {
        assert_eq!(Display::from_message(v), None);
    }
}
