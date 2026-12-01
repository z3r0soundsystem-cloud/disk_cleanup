//! Safe deletion: files are moved to the OS Trash / Recycle Bin, never removed permanently.

use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct TrashFailure {
    pub path: PathBuf,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct TrashReport {
    pub moved: Vec<PathBuf>,
    pub bytes_freed: u64,
    pub failed: Vec<TrashFailure>,
}

/// Check a path is something we're willing to trash: an existing regular file
/// (not a folder, not a symlink).
fn validate(path: &Path) -> Result<u64, String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.file_type().is_file() {
        return Err("not a regular file".into());
    }
    Ok(meta.len())
}

/// Move each file to the Trash using `mover`, collecting successes and failures.
/// One bad path never stops the rest.
pub fn trash_with<F>(paths: &[PathBuf], mover: F) -> TrashReport
where
    F: Fn(&Path) -> Result<(), String>,
{
    let mut report = TrashReport::default();
    for path in paths {
        let result = validate(path).and_then(|size| mover(path).map(|_| size));
        match result {
            Ok(size) => {
                report.bytes_freed += size;
                report.moved.push(path.clone());
            }
            Err(error) => report.failed.push(TrashFailure { path: path.clone(), error }),
        }
    }
    report
}

pub fn move_to_trash(paths: &[PathBuf]) -> TrashReport {
    trash_with(paths, |p| trash::delete(p).map_err(|e| e.to_string()))
}

/// Size of a file or folder (symlinks count as 0 and are not followed).
fn entry_size(path: &Path) -> Result<u64, String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if meta.is_dir() {
        Ok(walkdir::WalkDir::new(path)
            .follow_links(false)
            .into_iter()
            .flatten()
            .filter(|e| e.file_type().is_file())
            .filter_map(|e| e.metadata().ok())
            .map(|m| m.len())
            .sum())
    } else if meta.is_file() {
        Ok(meta.len())
    } else {
        Ok(0)
    }
}

/// Like [`trash_with`], but also accepts folders. Only for paths the app chose
/// itself (recommended cleanups), never for raw paths from the window.
pub fn trash_entries_with<F>(paths: &[PathBuf], mover: F) -> TrashReport
where
    F: Fn(&Path) -> Result<(), String>,
{
    let mut report = TrashReport::default();
    for path in paths {
        match entry_size(path).and_then(|size| mover(path).map(|_| size)) {
            Ok(size) => {
                report.bytes_freed += size;
                report.moved.push(path.clone());
            }
            Err(error) => report.failed.push(TrashFailure { path: path.clone(), error }),
        }
    }
    report
}

pub fn move_entries_to_trash(paths: &[PathBuf]) -> TrashReport {
    trash_entries_with(paths, |p| trash::delete(p).map_err(|e| e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn moves_files_and_reports_failures() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a.bin");
        let b = tmp.path().join("b.bin");
        fs::write(&a, [0u8; 100]).unwrap();
        fs::write(&b, [0u8; 50]).unwrap();
        let missing = tmp.path().join("missing.bin");
        let folder = tmp.path().join("folder");
        fs::create_dir(&folder).unwrap();

        // Stand-in for the OS trash: delete the file so we can check what was touched.
        let report = trash_with(&[a.clone(), missing.clone(), b.clone(), folder.clone()], |p| {
            fs::remove_file(p).map_err(|e| e.to_string())
        });

        assert_eq!(report.moved, vec![a.clone(), b.clone()]);
        assert_eq!(report.bytes_freed, 150);
        let failed: Vec<_> = report.failed.iter().map(|f| f.path.clone()).collect();
        assert_eq!(failed, vec![missing, folder.clone()]);
        assert!(!a.exists() && !b.exists());
        assert!(folder.exists(), "folders must never be touched");
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("target.bin");
        fs::write(&target, b"data").unwrap();
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();

        let report = trash_with(&[link], |_| panic!("mover must not be called for symlinks"));
        assert!(report.moved.is_empty());
        assert_eq!(report.failed.len(), 1);
        assert!(target.exists());
    }

    #[test]
    fn entries_can_be_folders_and_sizes_include_contents() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("cache");
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("a"), [0u8; 30]).unwrap();
        fs::write(dir.join("sub/b"), [0u8; 12]).unwrap();
        let missing = tmp.path().join("gone");
        let report = trash_entries_with(&[dir.clone(), missing], |p| fs::remove_dir_all(p).map_err(|e| e.to_string()));
        assert_eq!(report.moved, vec![dir.clone()]);
        assert_eq!(report.bytes_freed, 42);
        assert_eq!(report.failed.len(), 1);
        assert!(!dir.exists());
    }

    #[test]
    fn mover_errors_are_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a.bin");
        fs::write(&a, b"x").unwrap();
        let report = trash_with(std::slice::from_ref(&a), |_| Err("trash unavailable".into()));
        assert!(report.moved.is_empty());
        assert_eq!(report.failed[0].error, "trash unavailable");
        assert!(a.exists());
    }
}
