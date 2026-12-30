mod cache;
pub mod index;
mod limits;
pub mod report;
mod session;
pub mod timing;

use std::path::PathBuf;
pub fn codex_home() -> anyhow::Result<PathBuf> {
    if let Some(home) = std::env::var_os("CODEX_HOME").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(home));
    }
    Ok(PathBuf::from(
        std::env::var_os("USERPROFILE")
            .ok_or_else(|| anyhow::anyhow!("USERPROFILE unavailable"))?,
    )
    .join(".codex"))
}
