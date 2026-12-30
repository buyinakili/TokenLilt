//! The indexer owns SQLite and all mutable usage state. Only compact webview
//! packets cross threads, never pointers to UI state or COM interfaces.
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender},
    thread,
    time::{Duration, Instant},
};
use tokenlilt::{
    index::Index,
    report::{Reporter, Snapshot},
};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

enum Command {
    Refresh,
    Stop,
}

pub struct Packet {
    pub json: String,
    pub loading: bool,
    pub cache_issue: bool,
}
pub struct Worker {
    tx: Sender<Command>,
    rx: Option<Receiver<Packet>>,
    handle: Option<thread::JoinHandle<()>>,
}
impl Worker {
    pub fn start(
        home: PathBuf,
        cache: PathBuf,
        window: HWND,
        notify: u32,
    ) -> std::io::Result<Self> {
        let (commands, control) = mpsc::channel();
        let (send, receive) = mpsc::sync_channel(3);
        let hwnd = window as usize;
        let handle = thread::Builder::new()
            .name("TokenLilt index".into())
            .spawn(move || {
                let mut output = Output {
                    send,
                    hwnd,
                    notify,
                    last: None,
                    version: 0,
                };
                let mut index = Index::new(home.clone(), &cache);
                let mut reporter = Reporter::default();
                let mut force = true;
                let mut last_timing = Instant::now();
                loop {
                    let scan = index.scan(|partial| {
                        let first = reporter.snapshot(partial, true);
                        let _ = output.push(first, false);
                    });
                    match scan {
                        Ok(changed) => {
                            if changed || force || last_timing.elapsed() >= Duration::from_secs(90)
                            {
                                reporter.timings.update(&home);
                                last_timing = Instant::now();
                                let full = reporter.snapshot(&index, false);
                                if !output.push(
                                    full,
                                    !index.stats.persistent || index.stats.cache_errors > 0,
                                ) {
                                    return;
                                }
                            }
                        }
                        Err(_) => {
                            output.last = None;
                            if !output.post(Packet {
                                json: "{\"error\":true}".into(),
                                loading: false,
                                cache_issue: false,
                            }) {
                                return;
                            }
                        }
                    }
                    force = output.last.is_none();
                    match control.recv_timeout(Duration::from_secs(3)) {
                        Ok(Command::Refresh) => {
                            output.last = None;
                            force = true;
                        }
                        Ok(Command::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                        Err(RecvTimeoutError::Timeout) => {}
                    }
                }
            })?;
        Ok(Self {
            tx: commands,
            rx: Some(receive),
            handle: Some(handle),
        })
    }
    pub fn next(&self) -> Option<Packet> {
        self.rx.as_ref()?.try_recv().ok()
    }
    pub fn refresh(&self) {
        let _ = self.tx.send(Command::Refresh);
    }
    pub fn stopped(&self) -> bool {
        self.handle.as_ref().is_none_or(|h| h.is_finished())
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Stop);
        self.rx.take();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
struct Output {
    send: SyncSender<Packet>,
    hwnd: usize,
    notify: u32,
    last: Option<Snapshot>,
    version: u64,
}
impl Output {
    fn post(&self, packet: Packet) -> bool {
        if self.send.send(packet).is_err() {
            return false;
        }
        unsafe {
            PostMessageW(self.hwnd as HWND, self.notify, 0, 0);
        }
        true
    }
    fn push(&mut self, data: Snapshot, cache_issue: bool) -> bool {
        if self.last.as_ref() == Some(&data) {
            return true;
        }
        self.version += 1;
        let Ok(json) = data.message(self.last.as_ref(), self.version) else {
            return false;
        };
        if !self.post(Packet {
            json,
            loading: data.loading,
            cache_issue,
        }) {
            return false;
        }
        self.last = Some(data);
        true
    }
}
