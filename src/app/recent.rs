//! ROMs opened before.
use std::path::{Path, PathBuf};

const KEPT: usize = 6;

pub(super) fn list() -> Vec<PathBuf> {
    let text = super::play::setting("recent.txt").and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    text.lines().map(PathBuf::from).filter(|p| p.is_file()).take(KEPT).collect()
}

/// Put a ROM first. The list is only a help: if it cannot be written, nothing is said.
pub(super) fn add(path: &Path) -> Vec<PathBuf> {
    let path = std::path::absolute(path).unwrap_or(path.into());
    let mut all = list();
    all.retain(|p| *p != path);
    all.insert(0, path);
    all.truncate(KEPT);
    if let Some(f) = super::play::setting("recent.txt") {
        let text: String = all.iter().map(|p| format!("{}\n", p.display())).collect();
        let _ = std::fs::create_dir_all(f.parent().unwrap()).and_then(|()| std::fs::write(f, text));
    }
    all
}
