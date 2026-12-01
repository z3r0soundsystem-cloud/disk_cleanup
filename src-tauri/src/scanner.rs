//! Disk scanner: finds the largest files and groups of duplicate files under a root folder.
//!
//! Duplicates are found in three passes so we hash as little data as possible:
//! 1. group files by exact size (free, from metadata)
//! 2. within each size group, hash the first 64 KiB
//! 3. within each partial-hash group, hash the full file

use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

const PARTIAL_HASH_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct FileEntry {
    pub path: PathBuf,
    pub size: u64,
    /// Last modified time, seconds since the Unix epoch (0 if unknown).
    pub modified: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DuplicateGroup {
    pub size: u64,
    pub hash: String,
    pub files: Vec<FileEntry>,
    /// Space freed by keeping one copy and deleting the rest.
    pub reclaimable: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanOptions {
    /// How many of the largest files to return.
    pub top_n: usize,
    /// Ignore files smaller than this when looking for duplicates.
    pub min_duplicate_size: u64,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self { top_n: 200, min_duplicate_size: 1024 }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanResult {
    pub root: PathBuf,
    pub files_scanned: u64,
    pub bytes_scanned: u64,
    /// Paths that could not be read (permissions, broken links, ...).
    pub errors: u64,
    pub largest: Vec<FileEntry>,
    pub duplicates: Vec<DuplicateGroup>,
    pub reclaimable: u64,
}

/// Walk `root` and collect regular files. Symlinks are not followed, so we never
/// count the same data twice or loop forever.
fn collect_files(root: &Path) -> (Vec<FileEntry>, u64) {
    let mut files = Vec::new();
    let mut errors = 0u64;
    for entry in WalkDir::new(root).follow_links(false) {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => {
                errors += 1;
                continue;
            }
        };
        if !entry.file_type().is_file() {
            continue;
        }
        match entry.metadata() {
            Ok(meta) => {
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                files.push(FileEntry { path: entry.into_path(), size: meta.len(), modified });
            }
            Err(_) => errors += 1,
        }
    }
    (files, errors)
}

fn hash_file(path: &Path, limit: Option<usize>) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut remaining = limit.unwrap_or(usize::MAX);
    while remaining > 0 {
        let want = buf.len().min(remaining);
        let n = file.read(&mut buf[..want])?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        remaining -= n;
    }
    Ok(hasher.finalize().to_hex().to_string())
}

/// Split each group by a hash of its members, keeping only sub-groups with 2+ files.
fn refine(groups: Vec<Vec<FileEntry>>, limit: Option<usize>) -> Vec<(String, Vec<FileEntry>)> {
    groups
        .into_par_iter()
        .flat_map_iter(|group| {
            let mut by_hash: HashMap<String, Vec<FileEntry>> = HashMap::new();
            for f in group {
                if let Ok(h) = hash_file(&f.path, limit) {
                    by_hash.entry(h).or_default().push(f);
                }
            }
            by_hash.into_iter().filter(|(_, v)| v.len() > 1)
        })
        .collect()
}

pub fn find_duplicates(files: &[FileEntry], min_size: u64) -> Vec<DuplicateGroup> {
    let mut by_size: HashMap<u64, Vec<FileEntry>> = HashMap::new();
    for f in files.iter().filter(|f| f.size >= min_size.max(1)) {
        by_size.entry(f.size).or_default().push(f.clone());
    }
    let size_groups: Vec<Vec<FileEntry>> = by_size.into_values().filter(|v| v.len() > 1).collect();

    let partial = refine(size_groups, Some(PARTIAL_HASH_BYTES));
    let full = refine(partial.into_iter().map(|(_, v)| v).collect(), None);

    let mut groups: Vec<DuplicateGroup> = full
        .into_iter()
        .map(|(hash, mut files)| {
            files.sort_by(|a, b| a.path.cmp(&b.path));
            let size = files[0].size;
            DuplicateGroup { size, hash, reclaimable: size * (files.len() as u64 - 1), files }
        })
        .collect();
    groups.sort_by(|a, b| b.reclaimable.cmp(&a.reclaimable).then(a.hash.cmp(&b.hash)));
    groups
}

pub fn scan(root: &Path, opts: &ScanOptions) -> io::Result<ScanResult> {
    if !root.is_dir() {
        return Err(io::Error::new(io::ErrorKind::NotFound, format!("not a folder: {}", root.display())));
    }
    let (files, errors) = collect_files(root);
    let bytes_scanned = files.iter().map(|f| f.size).sum();

    let mut largest = files.clone();
    largest.sort_by(|a, b| b.size.cmp(&a.size).then(a.path.cmp(&b.path)));
    largest.truncate(opts.top_n);

    let duplicates = find_duplicates(&files, opts.min_duplicate_size);
    let reclaimable = duplicates.iter().map(|g| g.reclaimable).sum();

    Ok(ScanResult {
        root: root.to_path_buf(),
        files_scanned: files.len() as u64,
        bytes_scanned,
        errors,
        largest,
        duplicates,
        reclaimable,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(dir: &Path, name: &str, data: &[u8]) {
        let p = dir.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, data).unwrap();
    }

    #[test]
    fn finds_largest_files_in_order() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), "small.txt", &[1; 10]);
        write(tmp.path(), "sub/big.bin", &[2; 5000]);
        write(tmp.path(), "mid.bin", &[3; 2000]);

        let r = scan(tmp.path(), &ScanOptions { top_n: 2, min_duplicate_size: 1 }).unwrap();
        assert_eq!(r.files_scanned, 3);
        assert_eq!(r.bytes_scanned, 7010);
        let names: Vec<_> = r.largest.iter().map(|f| f.path.file_name().unwrap().to_owned()).collect();
        assert_eq!(names, ["big.bin", "mid.bin"]);
    }

    #[test]
    fn groups_exact_duplicates_only() {
        let tmp = tempfile::tempdir().unwrap();
        let data = vec![7u8; 100_000];
        write(tmp.path(), "a.bin", &data);
        write(tmp.path(), "nested/b.bin", &data);
        write(tmp.path(), "c.bin", &data);
        // Same size and same first 64 KiB, but different tail: not a duplicate.
        let mut almost = data.clone();
        *almost.last_mut().unwrap() = 8;
        write(tmp.path(), "almost.bin", &almost);
        // Same size, different content.
        write(tmp.path(), "other.bin", &vec![9u8; 100_000]);

        let r = scan(tmp.path(), &ScanOptions::default()).unwrap();
        assert_eq!(r.duplicates.len(), 1);
        let g = &r.duplicates[0];
        assert_eq!(g.files.len(), 3);
        assert_eq!(g.reclaimable, 200_000);
        assert_eq!(r.reclaimable, 200_000);
    }

    #[test]
    fn ignores_small_and_empty_files_for_duplicates() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), "e1", b"");
        write(tmp.path(), "e2", b"");
        write(tmp.path(), "s1", b"hi");
        write(tmp.path(), "s2", b"hi");
        let r = scan(tmp.path(), &ScanOptions { top_n: 10, min_duplicate_size: 1024 }).unwrap();
        assert!(r.duplicates.is_empty());
    }

    #[test]
    fn rejects_missing_folder() {
        assert!(scan(Path::new("/definitely/not/here"), &ScanOptions::default()).is_err());
    }
}
