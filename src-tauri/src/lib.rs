mod cleaner;
mod recommend;
mod scanner;

use scanner::{ScanOptions, ScanProgress, ScanResult};
use tauri::ipc::Channel;
use recommend::{RecommendProgress, Recommendation};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::State;

/// The last list of recommendations, so the window can only trash paths the app suggested.
#[derive(Default)]
struct LastRecommendations(Mutex<Vec<Recommendation>>);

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

/// Find recommended cleanups (caches, logs, build output, old installers), safest first.
#[tauri::command]
async fn find_recommendations(
    project_root: Option<String>,
    on_progress: Channel<RecommendProgress>,
    last: State<'_, LastRecommendations>,
) -> Result<Vec<Recommendation>, String> {
    let cx = recommend::Context::for_this_machine(project_root.map(PathBuf::from))
        .ok_or("could not find your home folder")?;
    let recs = tauri::async_runtime::spawn_blocking(move || {
        let mut progress = recommend::throttled(|p| {
            let _ = on_progress.send(p);
        });
        recommend::recommend(&cx, &mut progress)
    })
    .await
    .map_err(|e| e.to_string())?;
    *last.0.lock().unwrap() = recs.clone();
    Ok(recs)
}

/// Move the chosen recommendations (by id from the last list) to the Trash.
#[tauri::command]
async fn trash_recommendations(ids: Vec<usize>, last: State<'_, LastRecommendations>) -> Result<cleaner::TrashReport, String> {
    let paths: Vec<PathBuf> = {
        let recs = last.0.lock().unwrap();
        ids.iter()
            .filter_map(|id| recs.iter().find(|r| r.id == *id))
            .flat_map(recommend::trash_targets)
            .collect()
    };
    tauri::async_runtime::spawn_blocking(move || cleaner::move_entries_to_trash(&paths))
        .await
        .map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(LastRecommendations::default())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![scan_folder, move_to_trash, find_recommendations, trash_recommendations])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
