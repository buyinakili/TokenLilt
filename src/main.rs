#![windows_subsystem = "windows"]

mod desktop;
#[allow(dead_code)]
mod ipc;

use anyhow::{Context, Result};
use ipc::Handle;
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::ExitCode,
    ptr::null_mut,
    time::Instant,
};
use tokenlilt::{codex_home, index::Index, report::Reporter};
use windows_sys::{Win32::UI::WindowsAndMessaging::*, core::w};

fn diagnostic(home: PathBuf, data: &Path, output: Option<&Path>) -> Result<()> {
    let start = Instant::now();
    let mut index = Index::new(home.clone(), data);
    index.scan(|_| {})?;
    let mut reporter = Reporter::default();
    reporter.timings.update(&home);
    let report = reporter.snapshot(&index, false);
    let summary = report.summary(&index.stats, start.elapsed().as_millis());
    if let Some(path) = output {
        let mut file = fs::File::create_new(path)?;
        serde_json::to_writer_pretty(&mut file, &summary)?;
    } else {
        let _ = writeln!(std::io::stdout(), "{summary}");
    }
    anyhow::ensure!(index.stats.failed == 0, "Some log files were unreadable");
    Ok(())
}
fn launch(root: &Path, args: &[std::ffi::OsString]) -> Result<()> {
    let mode = args.first().and_then(|a| a.to_str());
    if mode == Some("--quit") {
        Handle::signal(&ipc::installation_event()?);
        return Ok(());
    }
    if mode == Some("--status") {
        anyhow::ensure!(
            Handle::exists(&format!("{}.Ready", ipc::installation_event()?)),
            "Not ready"
        );
        return Ok(());
    }
    let home = codex_home()?;
    let preview = if mode == Some("--preview") {
        Some(PathBuf::from(
            args.get(1).context("Missing preview directory")?,
        ))
    } else {
        None
    };
    let data = if let Some(path) = &preview {
        path.join("preview-state")
    } else {
        root.join("data")
    };
    fs::create_dir_all(&data)?;
    if mode == Some("--test") {
        let output = args
            .iter()
            .position(|s| s == "--out")
            .and_then(|i| args.get(i + 1))
            .map(Path::new);
        return diagnostic(home, &data, output);
    }
    let single = if preview.is_some() {
        r"Local\TokenLiltAppPreview"
    } else {
        ipc::WIDGET
    };
    let Some(_mutex) = Handle::acquire(single)? else {
        if preview.is_none() {
            fs::write(data.join("show"), b"1")?;
        }
        return Ok(());
    };
    desktop::run(home, data, root.join("ui"), preview)
}
fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let Ok(exe) = env::current_exe() else {
        return ExitCode::FAILURE;
    };
    let Some(root) = exe.parent() else {
        return ExitCode::FAILURE;
    };
    if let Err(e) = launch(root, &args) {
        if args.is_empty() {
            let msg = ipc::wide(&format!(
                "无法启动 TokenLilt。请检查可写目录和 WebView2 运行库。\n{e}"
            ));
            unsafe {
                MessageBoxW(
                    null_mut(),
                    msg.as_ptr(),
                    w!("TokenLilt"),
                    MB_OK | MB_ICONERROR,
                );
            }
        } else {
            let _ = writeln!(std::io::stderr(), "{e}");
            if args[0] == "--preview"
                && let Some(dir) = args.get(1)
            {
                let _ = fs::write(Path::new(dir).join("preview-error.txt"), format!("{e:?}"));
            }
        }
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
