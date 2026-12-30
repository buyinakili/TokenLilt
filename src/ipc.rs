//! Single-user, session-local coordination. Handle ownership stays in this module.
use std::{io, ptr::null};
use windows_sys::Win32::{Foundation::*, System::Threading::*};

pub const STOP_WIDGET: &str = r"Local\TokenLilt.Follow.Close";
pub const STOP_LINK: &str = r"Local\TokenLilt.Follow.Stop";
pub const LINK: &str = r"Local\TokenLilt.Follow";
pub const WIDGET: &str = r"Local\TokenLiltApp";

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
impl Handle {
    pub fn acquire(name: &str) -> io::Result<Option<Self>> {
        // Existence, not mutex ownership, defines the lifetime of an instance.
        unsafe {
            let h = CreateMutexW(null(), 0, wide(name).as_ptr());
            if h.is_null() {
                return Err(io::Error::last_os_error());
            }
            let already = GetLastError() == ERROR_ALREADY_EXISTS;
            let owned = Self(h);
            Ok((!already).then_some(owned))
        }
    }
    pub fn event(name: &str) -> io::Result<Self> {
        let h = unsafe { CreateEventW(null(), 0, 0, wide(name).as_ptr()) };
        if h.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self(h))
        }
    }
    pub fn wait(&self, ms: u32) -> bool {
        unsafe { WaitForSingleObject(self.0, ms) == WAIT_OBJECT_0 }
    }
    pub fn signal(name: &str) -> bool {
        unsafe {
            let h = OpenEventW(EVENT_MODIFY_STATE, 0, wide(name).as_ptr());
            if h.is_null() {
                return false;
            }
            let event = Self(h);
            SetEvent(event.0) != 0
        }
    }
    pub fn exists(name: &str) -> bool {
        unsafe {
            let h = OpenEventW(EVENT_MODIFY_STATE, 0, wide(name).as_ptr());
            if h.is_null() {
                false
            } else {
                drop(Self(h));
                true
            }
        }
    }
}
pub fn installation_event() -> io::Result<String> {
    let path = std::env::current_exe()?;
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("Missing program folder"))?;
    let mut h = std::hash::DefaultHasher::new();
    use std::hash::{Hash, Hasher};
    dir.to_string_lossy().to_lowercase().hash(&mut h);
    Ok(format!(r"Local\TokenLilt.Close.{:016x}", h.finish()))
}
