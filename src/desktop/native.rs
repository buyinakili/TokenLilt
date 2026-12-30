use super::layout::*;
use crate::ipc::wide;
use anyhow::{Result, ensure};
use std::{
    ptr::{null, null_mut},
    sync::atomic::{AtomicU32, Ordering},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

pub const DATA: u32 = WM_APP + 2;
pub const ACTION: u32 = WM_APP + 3;
pub const TRAY: u32 = WM_APP + 4;
pub const RESTORE_TRAY: u32 = WM_APP + 5;
pub const PERIODIC: usize = 1;
pub const OUTSIDE: usize = 2;
pub const QA: usize = 3;
static EXPLORER: AtomicU32 = AtomicU32::new(0);

// Win32 callbacks can dispatch nested messages. Forward only integer values, then
// mutate application state in the outer pump, never via aliased raw pointers.
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                super::canvas::paint(hwnd);
                return 0;
            }
            WM_ERASEBKGND => return 1,
            WM_CTLCOLOREDIT => return super::controls::edit_color(wparam as HDC),
            WM_MOUSEWHEEL => {
                PostMessageW(hwnd, ACTION, msg as usize, wparam as isize);
                return 0;
            }
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_CAPTURECHANGED
            | WM_DISPLAYCHANGE | WM_DPICHANGED | WM_MOUSELEAVE | WM_CLOSE | TRAY => {
                PostMessageW(
                    hwnd,
                    ACTION,
                    msg as usize,
                    if msg == WM_DPICHANGED { 0 } else { lparam },
                );
                return 0;
            }
            WM_KEYDOWN if wparam == VK_ESCAPE as usize => {
                PostMessageW(hwnd, ACTION, WM_KEYDOWN as usize, 0);
                return 0;
            }
            _ if msg != 0 && msg == EXPLORER.load(Ordering::Relaxed) => {
                PostMessageW(hwnd, RESTORE_TRAY, 0, 0);
                return 0;
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

pub struct Windows {
    pub pill: HWND,
    pub panel: HWND,
    tooltip: HWND,
    tip_text: Vec<u16>,
    tray_title: String,
    preview: bool,
}
impl Drop for Windows {
    fn drop(&mut self) {
        unsafe {
            if !self.preview {
                self.tray(NIM_DELETE);
            }
            if !self.tooltip.is_null() {
                DestroyWindow(self.tooltip);
            }
            DestroyWindow(self.panel);
            DestroyWindow(self.pill);
        }
    }
}
fn window(owner: HWND, is_pill: bool) -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = if is_pill {
            w!("TokenLilt.Widget.2")
        } else {
            w!("TokenLilt.Panel.2")
        };
        let descriptor = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: class,
            hCursor: LoadCursorW(null_mut(), if is_pill { IDC_HAND } else { IDC_ARROW }),
            ..Default::default()
        };
        ensure!(
            RegisterClassW(&descriptor) != 0,
            "Unable to register window"
        );
        let title = if is_pill {
            w!("TokenLilt · 用量")
        } else {
            w!("TokenLilt · 用量统计")
        };
        let extra = if is_pill { WS_EX_LAYERED } else { 0 };
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | extra,
            class,
            title,
            WS_POPUP | WS_CLIPCHILDREN,
            0,
            0,
            100,
            30,
            owner,
            null_mut(),
            instance,
            null(),
        );
        ensure!(!hwnd.is_null(), "Unable to create window");
        Ok(hwnd)
    }
}
impl Windows {
    pub fn new(preview: bool) -> Result<Self> {
        unsafe {
            InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_WIN95_CLASSES,
            });
            EXPLORER.store(
                RegisterWindowMessageW(w!("TaskbarCreated")),
                Ordering::Relaxed,
            );
            let pill = window(null_mut(), true)?;
            let panel = window(pill, false)?;
            let tooltip = CreateWindowExW(
                WS_EX_TOPMOST,
                TOOLTIPS_CLASSW,
                null(),
                WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                pill,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            let mut win = Self {
                pill,
                panel,
                tooltip,
                tip_text: wide("TokenLilt"),
                tray_title: "TokenLilt · 用量".into(),
                preview,
            };
            win.update_tooltip(TTM_ADDTOOLW);
            if !preview {
                win.tray(NIM_ADD);
            }
            SetTimer(pill, PERIODIC, 750, None);
            Ok(win)
        }
    }

    pub fn set_panel_rect(&self, rect: RECT, d: i32) {
        unsafe {
            SetWindowPos(
                self.panel,
                HWND_TOPMOST,
                rect.left,
                rect.top,
                width(rect),
                height(rect),
                SWP_NOACTIVATE,
            );
            let region = CreateRoundRectRgn(0, 0, width(rect) + 1, height(rect) + 1, d, d);
            // Ownership passes to the window on success only.
            if !region.is_null() && SetWindowRgn(self.panel, region, 1) == 0 {
                DeleteObject(region);
            }
        }
    }
    pub fn pin(&self) {
        unsafe {
            for hwnd in [self.pill, self.panel] {
                if IsWindowVisible(hwnd) != 0
                    && GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST == 0
                {
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
        }
    }
    pub fn focused(&self) -> bool {
        unsafe {
            let current = GetForegroundWindow();
            let root = GetAncestor(current, GA_ROOTOWNER);
            current.is_null()
                || current == self.pill
                || current == self.panel
                || root == self.pill
                || root == self.panel
        }
    }
    pub fn show_panel(&self, visible: bool) {
        unsafe {
            if visible {
                ShowWindow(
                    self.panel,
                    if self.preview {
                        SW_SHOWNOACTIVATE
                    } else {
                        SW_SHOW
                    },
                );
                if !self.preview {
                    SetForegroundWindow(self.panel);
                    SetFocus(self.panel);
                }
                if !self.preview {
                    SetTimer(self.pill, OUTSIDE, 32, None);
                }
                self.pin();
            } else {
                KillTimer(self.pill, OUTSIDE);
                ShowWindow(self.panel, SW_HIDE);
            }
        }
    }
    pub fn update_title(&mut self, text: &str) {
        if self.tray_title == text {
            return;
        }
        self.tray_title = text.to_owned();
        if !self.preview {
            self.tray(NIM_MODIFY);
        }
        self.tip_text = wide(text.strip_prefix("TokenLilt · ").unwrap_or(text));
        self.update_tooltip(TTM_UPDATETIPTEXTW);
    }
    fn update_tooltip(&mut self, message: u32) {
        let data = TTTOOLINFOW {
            cbSize: size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_IDISHWND | TTF_SUBCLASS,
            hwnd: self.pill,
            uId: self.pill as usize,
            lpszText: self.tip_text.as_mut_ptr(),
            ..Default::default()
        };
        unsafe {
            SendMessageW(self.tooltip, message, 0, &data as *const _ as isize);
        }
    }
    pub fn tray(&self, mode: u32) {
        if self.preview {
            return;
        }
        unsafe {
            // A standard Windows application glyph keeps the tray menu accessible.
            // No brand icon or custom executable icon is installed.
            let mut item = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.pill,
                uID: 1,
                uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                uCallbackMessage: TRAY,
                hIcon: LoadIconW(null_mut(), IDI_APPLICATION),
                ..Default::default()
            };
            for (dest, c) in item
                .szTip
                .iter_mut()
                .take(127)
                .zip(self.tray_title.encode_utf16())
            {
                *dest = c;
            }
            Shell_NotifyIconW(mode, &item);
        }
    }
    pub fn menu(&self) -> i32 {
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return 0;
            }
            AppendMenuW(menu, MF_STRING, 1, w!("显示 / 收起"));
            AppendMenuW(menu, MF_STRING, 2, w!("移回主屏幕"));
            AppendMenuW(menu, MF_STRING, 3, w!("退出"));
            let p = cursor();
            SetForegroundWindow(self.pill);
            let result = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                p.x,
                p.y,
                0,
                self.pill,
                null(),
            );
            DestroyMenu(menu);
            PostMessageW(self.pill, WM_NULL, 0, 0);
            result
        }
    }
}
pub fn cursor() -> POINT {
    let mut pos = POINT::default();
    unsafe {
        GetCursorPos(&mut pos);
    }
    pos
}
pub fn button_down() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
        .iter()
        .any(|k| unsafe { GetAsyncKeyState(*k as i32) < 0 })
}
pub fn track_leave(hwnd: HWND) {
    let mut info = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    unsafe {
        TrackMouseEvent(&mut info);
    }
}
