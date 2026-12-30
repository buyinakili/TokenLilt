//! Run twice with the same scratch directory to measure cold and warm indexing.
//! Prints only totals. Use a separate cache while the widget is running.
use std::{path::PathBuf, time::Instant};
use tokenlilt::{codex_home, index::Index, report::Reporter};

fn main() -> anyhow::Result<()> {
    let dir = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or_else(|| anyhow::anyhow!("Provide a scratch cache directory"))?,
    );
    let home = codex_home()?;
    let start = Instant::now();
    let mut index = Index::new(home.clone(), &dir);
    let mut reporter = Reporter::default();
    let mut partial = None;
    index.scan(|_| partial = Some(start.elapsed().as_millis()))?;
    reporter.timings.update(&home);
    let report = reporter.snapshot(&index, false);
    let data = report.message(None, 1)?;
    let mut stats = report.summary(&index.stats, start.elapsed().as_millis());
    stats["first_result_ms"] = partial.map(|v| v as u64).into();
    stats["json_bytes"] = data.len().into();
    println!("{stats}");
    Ok(())
}
