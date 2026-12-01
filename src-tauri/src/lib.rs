mod cleaner;
mod scanner;

use scanner::{ScanOptions, ScanProgress, ScanResult};
use tauri::ipc::Channel;
use std::path::PathBuf;

/// Scan a folder for its largest files and duplicate files.
/// Runs on a blocking thread so the window stays responsive.
#[tauri::command]
async fn scan_folder(
    path: String,
    top_n: Option<usize>,
    min_duplicate_size: Option<u64>,
    on_progress: Channel<ScanProgress>,
) -> Result<ScanResult, String> {
    let defaults = ScanOptions::default();
    let opts = ScanOptions {
        top_n: top_n.unwrap_or(defaults.top_n),
        min_duplicate_size: min_duplicate_size.unwrap_or(defaults.min_duplicate_size),
    };
    tauri::async_runtime::spawn_blocking(move || {
        let send = |p: ScanProgress| {
            // A closed window just means nobody is listening; keep scanning.
            let _ = on_progress.send(p);
        };
        scanner::scan_with_progress(&PathBuf::from(path), &opts, &send)
    })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

/// Move files to the OS Trash / Recycle Bin. Never deletes permanently.
#[tauri::command]
async fn move_to_trash(paths: Vec<String>) -> Result<cleaner::TrashReport, String> {
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    tauri::async_runtime::spawn_blocking(move || cleaner::move_to_trash(&paths))
        .await
        .map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![scan_folder, move_to_trash])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
