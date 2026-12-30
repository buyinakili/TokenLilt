#![windows_subsystem = "windows"]
//! The helper observes only visible top-level Codex Desktop windows. It never
//! starts Codex, reads chat data or restarts a widget the user manually closed.
use std::{
    io,
    process::{Command, ExitCode},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::*, Storage::Packaging::Appx::GetPackageFamilyName, System::Threading::*,
    UI::WindowsAndMessaging::*,
};
#[allow(dead_code)]
#[path = "../ipc.rs"]
mod ipc;
use ipc::Handle;

fn candidate(hwnd: HWND) -> Option<u32> {
    let mut pid = 0;
    unsafe {
        if hwnd.is_null()
            || IsWindowVisible(hwnd) == 0
            || !GetWindow(hwnd, GW_OWNER).is_null()
            || (GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW))
                != 0
            || (GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CHILD) != 0
            || GetWindowThreadProcessId(hwnd, &mut pid) == 0
        {
            return None;
        }
    }
    Some(pid)
}
fn is_desktop(pid: u32) -> bool {
    unsafe {
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc.is_null() {
            return false;
        }
        let mut family = [0u16; 256];
        let mut flen = family.len() as u32;
        let mut path = [0u16; 2048];
        let mut len = path.len() as u32;
        let ok = GetPackageFamilyName(proc, &mut flen, family.as_mut_ptr()) == 0
            && String::from_utf16_lossy(
                &family[..family.iter().position(|c| *c == 0).unwrap_or(family.len())],
            )
            .eq_ignore_ascii_case("OpenAI.Codex_2p2nqsd0c76g0")
            && QueryFullProcessImageNameW(proc, 0, path.as_mut_ptr(), &mut len) != 0;
        CloseHandle(proc);
        if !ok {
            return false;
        }
        let image = String::from_utf16_lossy(&path[..len as usize]).to_lowercase();
        image.ends_with(r"\app\chatgpt.exe") || image.ends_with(r"\app\codex.exe")
    }
}

struct Desktop {
    last: HWND,
    pid: u32,
}
unsafe extern "system" fn find(hwnd: HWND, data: LPARAM) -> i32 {
    if let Some(pid) = candidate(hwnd)
        && is_desktop(pid)
    {
        // EnumWindows is synchronous and borrows this Desktop only during the call.
        unsafe {
            *(data as *mut Desktop) = Desktop { last: hwnd, pid };
        }
        return 0;
    }
    1
}
impl Desktop {
    fn visible(&mut self) -> bool {
        if candidate(self.last) == Some(self.pid) {
            return true;
        }
        self.last = null_mut();
        unsafe {
            EnumWindows(Some(find), self as *mut Desktop as isize);
        }
        !self.last.is_null()
    }
}

#[derive(Default)]
struct Follow {
    active: bool,
    misses: u8,
}
#[derive(PartialEq, Debug)]
enum Action {
    Start,
    Stop,
    Wait,
}
impl Follow {
    fn tick(&mut self, visible: bool) -> Action {
        if visible {
            self.misses = 0;
            if !self.active {
                self.active = true;
                return Action::Start;
            }
        } else if self.active {
            self.misses += 1;
            if self.misses >= 2 {
                self.active = false;
                self.misses = 0;
                return Action::Stop;
            }
        }
        Action::Wait
    }
}

fn run() -> io::Result<ExitCode> {
    let mut desktop = Desktop {
        last: null_mut(),
        pid: 0,
    };
    match std::env::args_os()
        .nth(1)
        .and_then(|s| s.into_string().ok())
        .as_deref()
    {
        Some("--detect") => {
            return Ok(if desktop.visible() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            });
        }
        Some("--stop") => {
            Handle::signal(ipc::STOP_LINK);
            return Ok(ExitCode::SUCCESS);
        }
        Some(_) => return Ok(ExitCode::FAILURE),
        None => {}
    }
    let Some(_mutex) = Handle::acquire(ipc::LINK)? else {
        return Ok(ExitCode::SUCCESS);
    };
    let stop = Handle::event(ipc::STOP_LINK)?;
    let widget = ipc::installation_event()?;
    let path = std::env::current_exe()?.with_file_name("TokenLilt.exe");
    let mut follow = Follow::default();
    loop {
        match follow.tick(desktop.visible()) {
            Action::Start if !Handle::exists(&widget) && !Handle::exists(ipc::STOP_WIDGET) => {
                if let Some(dir) = path.parent() {
                    // The widget is independent and may outlive this helper.
                    #[allow(clippy::zombie_processes)]
                    if Command::new(&path).current_dir(dir).spawn().is_err() {
                        follow.active = false;
                    }
                }
            }
            Action::Stop => {
                Handle::signal(&widget);
            }
            _ => {}
        }
        if stop.wait(800) {
            break;
        }
    }
    Ok(ExitCode::SUCCESS)
}
fn main() -> ExitCode {
    run().unwrap_or(ExitCode::FAILURE)
}

#[test]
fn manual_close_stays_closed_until_new_desktop_session() {
    let mut follow = Follow::default();
    let got = [false, true, true, false, true, false, false, true].map(|v| follow.tick(v));
    use Action::*;
    assert_eq!(got, [Wait, Start, Wait, Wait, Wait, Wait, Stop, Start]);
}
