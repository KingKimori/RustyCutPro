use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

fn sibling_with_ext(path: &Path, extra_ext: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(extra_ext);
    path.with_file_name(name)
}

/// Atomically writes `data` to `path` with fsync + `.bak` rotation so a crash or
/// sudden power outage cannot leave a half-written or corrupted file behind.
pub fn write_atomic(path: &Path, data: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = sibling_with_ext(path, ".tmp");
    let bak = sibling_with_ext(path, ".bak");

    {
        let mut f = File::create(&tmp)?;
        f.write_all(data.as_bytes())?;
        f.sync_all()?;
    }

    if path.exists() {
        // Keep the previous known-good version as `.bak` before replacing
        let _ = fs::copy(path, &bak);
    }

    fs::rename(&tmp, path)?;
    Ok(())
}

/// Reads `path`, automatically falling back to its `.bak` backup if the primary
/// file is missing or unexpectedly empty (e.g., after an abrupt power cut).
pub fn read_with_backup(path: &Path) -> Option<String> {
    if let Ok(text) = fs::read_to_string(path) {
        if !text.trim().is_empty() {
            return Some(text);
        }
    }
    let bak = sibling_with_ext(path, ".bak");
    if let Ok(text) = fs::read_to_string(&bak) {
        if !text.trim().is_empty() {
            return Some(text);
        }
    }
    None
}
