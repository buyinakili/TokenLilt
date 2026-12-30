use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::*,
};

pub fn work_area(at: POINT) -> RECT {
    unsafe {
        let mut m = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut m) != 0 {
            m.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1280,
                bottom: 720,
            }
        }
    }
}
pub fn point(x: i32, y: i32) -> POINT {
    POINT { x, y }
}
pub fn px(n: i32, s: f32) -> i32 {
    (n as f32 * s).round_ties_even() as i32
}
pub fn initial(scale: f32) -> POINT {
    let main = work_area(point(0, 0));
    point(main.right - px(96, scale), main.top + px(78, scale))
}
pub fn contains(r: RECT, p: POINT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}
pub fn width(r: RECT) -> i32 {
    r.right - r.left
}
pub fn height(r: RECT) -> i32 {
    r.bottom - r.top
}
pub fn equal(a: RECT, b: RECT) -> bool {
    a.left == b.left && a.right == b.right && a.top == b.top && a.bottom == b.bottom
}
pub fn place(a: RECT, origin: POINT, scale: f32, widget_width: i32) -> (RECT, RECT) {
    let cw = px(widget_width, scale);
    let ch = px(30, scale);
    let left = origin.x.min(a.right - cw).max(a.left);
    let top = origin.y.min(a.bottom - ch).max(a.top);
    let right = left + cw;
    let bottom = top + ch;
    let pill = RECT {
        left,
        top,
        right,
        bottom,
    };

    let gap = px(5, scale);
    let w = px(500, scale).min(width(a) - 8).max(1);
    let mut h = px(540, scale).min(height(a) - 8).max(1);
    let below = a.bottom - bottom - gap - 3;
    let above = top - a.top - gap - 3;
    let mut x = if left + w <= a.right - 3 {
        left
    } else {
        right - w
    };
    let y = if h > below.max(above) && (left - a.left).max(a.right - right) > w + gap + 4 {
        x = if left - a.left > w + gap + 3 {
            left - gap - w
        } else {
            right + gap
        };
        top
    } else {
        h = h.min(below.max(above)).max(1);
        if below >= h {
            bottom + gap
        } else {
            top - gap - h
        }
    };
    let x = x.min(a.right - w - 3).max(a.left + 3);
    let y = y.min(a.bottom - h - 3).max(a.top + 3);
    (
        pill,
        RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        },
    )
}
#[test]
fn stays_on_screen_and_never_overlaps() {
    for (x, y, w, h) in [
        (0, 0, 1920, 1040),
        (-2560, 0, 2560, 1400),
        (0, -720, 1280, 720),
        (0, 0, 800, 600),
    ] {
        let a = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        for s in [1., 1.25, 1.5, 1.75, 2.] {
            for width in [72, 110] {
                for origin in [
                    point(x, y),
                    point(x + w / 2, y + h / 2),
                    point(x + w, y + h),
                    point(x - 400, y - 900),
                ] {
                    let (p, r) = place(a, origin, s, width);
                    assert!(
                        p.left >= a.left
                            && p.top >= a.top
                            && p.right <= a.right
                            && p.bottom <= a.bottom
                    );
                    assert!(
                        r.left >= a.left
                            && r.top >= a.top
                            && r.right <= a.right
                            && r.bottom <= a.bottom
                    );
                    assert!(
                        p.left >= r.right
                            || p.right <= r.left
                            || p.top >= r.bottom
                            || p.bottom <= r.top
                    );
                }
            }
        }
    }
}
