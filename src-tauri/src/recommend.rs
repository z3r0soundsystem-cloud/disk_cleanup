//! Recommended cleanups: known caches, logs, temp folders, developer build output
//! and old installers, each with a safety tier and a plain-language reason.
//!
//! Everything here is a suggestion. Nothing is deleted without the user choosing it,
//! and deletion always goes through the OS Trash.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use walkdir::WalkDir;

/// How safe an item is to delete. Lower is safer; results are sorted by this.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum Safety {
    /// Regenerated automatically; deleting has no lasting effect.
    Safe,
    /// Can be rebuilt or re-downloaded, but that takes time or bandwidth.
    LikelySafe,
    /// Might hold something you still want; look before deleting.
    ReviewFirst,
}

/// What gets moved to the Trash.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Target {
    /// The path itself (a file or a whole folder).
    Item,
    /// Everything inside the folder, keeping the folder (apps expect it to exist).
    Contents,
}

#[derive(Debug, Clone, Serialize)]
pub struct Recommendation {
    /// Stable id for this result set, used when the user picks items to trash.
    pub id: usize,
    pub path: PathBuf,
    pub title: String,
    pub category: &'static str,
    pub safety: Safety,
    pub reason: String,
    pub target: Target,
    pub size: u64,
    pub files: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecommendProgress {
    pub current: String,
    pub found: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
    Linux,
}

impl Os {
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Os::Mac
        } else if cfg!(windows) {
            Os::Windows
        } else {
            Os::Linux
        }
    }
}

/// Everything the rules depend on, so tests can point them at a temp folder.
pub struct Context {
    pub os: Os,
    pub home: PathBuf,
    /// Windows %TEMP% / %LOCALAPPDATA% / %WINDIR%, or the Unix temp dir.
    pub temp: Option<PathBuf>,
    pub local_app_data: Option<PathBuf>,
    pub windir: Option<PathBuf>,
    /// Where to look for developer build folders (usually the home folder).
    pub project_root: PathBuf,
    pub now: SystemTime,
    /// Items smaller than this are left out as not worth the bother.
    pub min_size: u64,
}

impl Context {
    pub fn for_this_machine(project_root: Option<PathBuf>) -> Option<Self> {
        let home = dirs::home_dir()?;
        let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
        Some(Self {
            os: Os::current(),
            project_root: project_root.unwrap_or_else(|| home.clone()),
            home,
            temp: if cfg!(windows) { env("TEMP") } else { None },
            local_app_data: env("LOCALAPPDATA"),
            windir: env("WINDIR"),
            now: SystemTime::now(),
            min_size: 1024 * 1024,
        })
    }
}

/// A fixed location to check.
struct Known {
    path: PathBuf,
    title: &'static str,
    category: &'static str,
    safety: Safety,
    target: Target,
    reason: &'static str,
}

const CACHES: &str = "Caches";
const LOGS: &str = "Logs & crash reports";
const TEMP: &str = "Temporary files";
const DEV: &str = "Developer files";
const DOWNLOADS: &str = "Downloads";
const BACKUPS: &str = "Backups";

fn known_locations(cx: &Context) -> Vec<Known> {
    let h = &cx.home;
    let mut v = Vec::new();
    let mut add = |path: PathBuf, title, category, safety, target, reason| {
        v.push(Known { path, title, category, safety, target, reason })
    };

    // Package-manager caches: same idea on every OS.
    let npm = match (cx.os, &cx.local_app_data) {
        (Os::Windows, Some(l)) => l.join("npm-cache"),
        _ => h.join(".npm").join("_cacache"),
    };
    add(npm, "npm package cache", DEV, Safety::Safe, Target::Contents,
        "Copies of downloaded npm packages. npm downloads them again when a project needs them.");
    add(h.join(".cargo").join("registry").join("cache"), "Rust crate download cache", DEV, Safety::Safe, Target::Contents,
        "Compressed copies of downloaded Rust crates. Cargo downloads them again when needed.");
    add(h.join(".gradle").join("caches"), "Gradle cache", DEV, Safety::LikelySafe, Target::Contents,
        "Downloaded Java/Android dependencies and build caches. Gradle rebuilds it, but the next build will be slower and needs internet.");

    match cx.os {
        Os::Mac => {
            let lib = h.join("Library");
            add(lib.join("Caches"), "App caches", CACHES, Safety::Safe, Target::Contents,
                "Temporary data apps keep to load faster. Apps rebuild it automatically; some may feel slower the first time you open them. Quit open apps first.");
            add(lib.join("Logs"), "App logs", LOGS, Safety::Safe, Target::Contents,
                "Diagnostic text that apps write while running. Only useful when troubleshooting a problem.");
            let dev = lib.join("Developer");
            add(dev.join("Xcode").join("DerivedData"), "Xcode build data", DEV, Safety::Safe, Target::Contents,
                "Intermediate build output from Xcode. Xcode recreates it on the next build.");
            add(dev.join("CoreSimulator").join("Caches"), "iOS Simulator caches", DEV, Safety::Safe, Target::Contents,
                "Caches used by the iOS Simulator. Recreated automatically.");
            add(dev.join("Xcode").join("iOS DeviceSupport"), "iOS device support files", DEV, Safety::LikelySafe, Target::Contents,
                "Debug symbols copied from iPhones you connected to Xcode. Xcode copies them again the next time you connect that device.");
            add(dev.join("Xcode").join("Archives"), "Xcode archives", DEV, Safety::ReviewFirst, Target::Contents,
                "Builds you archived for release. Keep any you might need to debug crash reports for.");
            add(lib.join("Application Support").join("MobileSync").join("Backup"), "iPhone and iPad backups", BACKUPS, Safety::ReviewFirst, Target::Contents,
                "Local backups of your devices. Only delete backups of devices you no longer have or that are backed up to iCloud.");
        }
        Os::Windows => {
            if let Some(t) = &cx.temp {
                add(t.clone(), "Your temporary files", TEMP, Safety::Safe, Target::Contents,
                    "Scratch files that programs and installers leave behind. Files still in use are skipped automatically.");
            }
            if let Some(w) = &cx.windir {
                add(w.join("Temp"), "Windows temporary files", TEMP, Safety::Safe, Target::Contents,
                    "System-wide scratch files. Some need administrator rights and will be skipped.");
                add(w.join("SoftwareDistribution").join("Download"), "Windows Update downloads", TEMP, Safety::LikelySafe, Target::Contents,
                    "Update files Windows already installed. Windows downloads them again if an update still needs them. Needs administrator rights.");
            }
            if let Some(l) = &cx.local_app_data {
                add(l.join("CrashDumps"), "Crash dumps", LOGS, Safety::Safe, Target::Contents,
                    "Memory snapshots saved when programs crashed. Only useful to developers debugging that crash.");
                add(l.join("Microsoft").join("Windows").join("INetCache"), "Internet cache", CACHES, Safety::Safe, Target::Contents,
                    "Cached web content used by Windows and older browsers. Rebuilt automatically.");
                add(l.join("D3DSCache"), "DirectX shader cache", CACHES, Safety::Safe, Target::Contents,
                    "Pre-compiled graphics shaders. Games rebuild them; the first launch may be a bit slower.");
            }
        }
        Os::Linux => {
            add(h.join(".cache"), "App caches", CACHES, Safety::Safe, Target::Contents,
                "Temporary data apps keep to load faster (thumbnails, browser caches, pip, etc.). Rebuilt automatically. Close open apps first.");
            add(h.join(".local").join("share").join("Trash"), "Trash", BACKUPS, Safety::ReviewFirst, Target::Item,
                "Files you already deleted. Emptying it from your file manager frees the space; check nothing in it is still needed.");
        }
    }
    v
}

/// Folder sizes, skipping symlinks. Returns (bytes, files).
fn measure(path: &Path) -> (u64, u64) {
    let mut bytes = 0;
    let mut files = 0;
    for e in WalkDir::new(path).follow_links(false).into_iter().flatten() {
        if let (true, Ok(m)) = (e.file_type().is_file(), e.metadata()) {
            bytes += m.len();
            files += 1;
        }
    }
    (bytes, files)
}

/// A developer build folder recognised by its name and a marker file next to it.
struct DevPattern {
    dir: &'static str,
    /// File that must exist in the parent folder (None = name alone is enough).
    marker: Option<&'static str>,
    title: &'static str,
    safety: Safety,
    reason: &'static str,
}

const DEV_PATTERNS: &[DevPattern] = &[
    DevPattern { dir: "node_modules", marker: Some("package.json"), title: "node_modules", safety: Safety::LikelySafe,
        reason: "Installed JavaScript packages for this project. Run npm install (or yarn/pnpm) to get them back." },
    DevPattern { dir: "target", marker: Some("Cargo.toml"), title: "Rust build output", safety: Safety::Safe,
        reason: "Compiled Rust output. cargo build recreates it." },
    DevPattern { dir: "__pycache__", marker: None, title: "Python bytecode cache", safety: Safety::Safe,
        reason: "Compiled Python files. Python recreates them automatically." },
    DevPattern { dir: ".venv", marker: None, title: "Python virtual environment", safety: Safety::LikelySafe,
        reason: "Installed Python packages for this project. Recreate it with python -m venv and pip install." },
    DevPattern { dir: ".next", marker: Some("package.json"), title: "Next.js build output", safety: Safety::Safe,
        reason: "Next.js build cache and output. Recreated by the next build or dev run." },
    DevPattern { dir: ".gradle", marker: Some("settings.gradle"), title: "Gradle project cache", safety: Safety::Safe,
        reason: "Per-project Gradle cache. Recreated on the next build." },
];

/// Folders under the project root we never descend into while looking for build output.
fn skip_dir(name: &str) -> bool {
    matches!(name, "Library" | "AppData" | ".Trash" | ".cache" | ".cargo" | ".npm" | ".rustup" | ".git" | "Applications")
}

const INSTALLER_EXTS: &[&str] = &["dmg", "pkg", "exe", "msi", "iso", "deb", "rpm", "appimage"];
const INSTALLER_AGE: Duration = Duration::from_secs(30 * 24 * 3600);

fn old_installers(cx: &Context, out: &mut Vec<Recommendation>) {
    let Ok(entries) = std::fs::read_dir(cx.home.join("Downloads")) else { return };
    for e in entries.flatten() {
        let path = e.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        if !meta.is_file() {
            continue;
        }
        let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
        if !INSTALLER_EXTS.contains(&ext.as_str()) {
            continue;
        }
        let age = meta.modified().ok().and_then(|m| cx.now.duration_since(m).ok()).unwrap_or_default();
        if age < INSTALLER_AGE || meta.len() < cx.min_size {
            continue;
        }
        let days = age.as_secs() / 86400;
        out.push(Recommendation {
            id: 0,
            title: format!("Old installer ({} days old)", days),
            path,
            category: DOWNLOADS,
            safety: Safety::LikelySafe,
            reason: "Installer or disk image you downloaded over a month ago. If the app is installed, you don't need it; you can download it again from the publisher.".into(),
            target: Target::Item,
            size: meta.len(),
            files: 1,
        });
    }
}

fn dev_folders(cx: &Context, out: &mut Vec<Recommendation>, progress: &mut dyn FnMut(&Path, u64)) {
    let mut it = WalkDir::new(&cx.project_root).follow_links(false).max_depth(8).into_iter();
    while let Some(entry) = it.next() {
        let Ok(entry) = entry else { continue };
        if !entry.file_type().is_dir() || entry.depth() == 0 {
            continue;
        }
        progress(entry.path(), out.len() as u64);
        let name = entry.file_name().to_string_lossy();
        if skip_dir(&name) {
            it.skip_current_dir();
            continue;
        }
        let Some(p) = DEV_PATTERNS.iter().find(|p| p.dir == name) else { continue };
        let parent = entry.path().parent().unwrap_or(entry.path());
        if p.marker.is_some_and(|m| !parent.join(m).exists()) {
            continue;
        }
        it.skip_current_dir();
        let (size, files) = measure(entry.path());
        if size < cx.min_size {
            continue;
        }
        let project = parent.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        out.push(Recommendation {
            id: 0,
            path: entry.path().to_path_buf(),
            title: format!("{} in {}", p.title, project),
            category: DEV,
            safety: p.safety,
            reason: p.reason.into(),
            target: Target::Item,
            size,
            files,
        });
    }
}

/// Build the sorted list of recommendations: safest first, then biggest first.
pub fn recommend(cx: &Context, progress: &mut dyn FnMut(&Path, u64)) -> Vec<Recommendation> {
    let mut out = Vec::new();
    for k in known_locations(cx) {
        if !k.path.is_dir() {
            continue;
        }
        progress(&k.path, out.len() as u64);
        let (size, files) = measure(&k.path);
        if size < cx.min_size {
            continue;
        }
        out.push(Recommendation {
            id: 0,
            path: k.path,
            title: k.title.into(),
            category: k.category,
            safety: k.safety,
            reason: k.reason.into(),
            target: k.target,
            size,
            files,
        });
    }
    old_installers(cx, &mut out);
    dev_folders(cx, &mut out, progress);

    // A known location may contain a dev folder we also found; keep the outer one.
    let roots: Vec<PathBuf> = out.iter().map(|r| r.path.clone()).collect();
    out.retain(|r| !roots.iter().any(|o| o != &r.path && r.path.starts_with(o)));

    out.sort_by(|a, b| a.safety.cmp(&b.safety).then(b.size.cmp(&a.size)).then(a.path.cmp(&b.path)));
    for (i, r) in out.iter_mut().enumerate() {
        r.id = i;
    }
    out
}

/// Throttle progress callbacks to one every 80 ms.
pub fn throttled(mut f: impl FnMut(RecommendProgress)) -> impl FnMut(&Path, u64) {
    let mut last: Option<Instant> = None;
    move |path, found| {
        let now = Instant::now();
        if last.is_some_and(|t| now.duration_since(t) < Duration::from_millis(80)) {
            return;
        }
        last = Some(now);
        f(RecommendProgress { current: path.display().to_string(), found });
    }
}

/// The concrete paths to move to the Trash for a recommendation.
pub fn trash_targets(r: &Recommendation) -> Vec<PathBuf> {
    match r.target {
        Target::Item => vec![r.path.clone()],
        Target::Contents => std::fs::read_dir(&r.path)
            .map(|rd| rd.flatten().map(|e| e.path()).collect())
            .unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn file(p: &Path, size: usize) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, vec![0u8; size]).unwrap();
    }

    fn cx(home: &Path, os: Os) -> Context {
        Context {
            os,
            home: home.into(),
            temp: None,
            local_app_data: None,
            windir: None,
            project_root: home.into(),
            now: SystemTime::now() + Duration::from_secs(60 * 24 * 3600),
            min_size: 1000,
        }
    }

    #[test]
    fn finds_known_locations_and_dev_folders_sorted_by_safety_then_size() {
        let tmp = tempfile::tempdir().unwrap();
        let h = tmp.path();
        file(&h.join(".cache/thumbs/a.png"), 5000);
        file(&h.join("code/web/package.json"), 10);
        file(&h.join("code/web/node_modules/react/index.js"), 9000);
        file(&h.join("code/rs/Cargo.toml"), 10);
        file(&h.join("code/rs/target/debug/app"), 3000);
        // A folder called target without Cargo.toml is not build output.
        file(&h.join("photos/target/me.jpg"), 50_000);
        // node_modules inside node_modules is covered by the outer one.
        file(&h.join("code/web/node_modules/x/package.json"), 10);
        file(&h.join("code/web/node_modules/x/node_modules/y/big.js"), 4000);
        // Too small to bother.
        file(&h.join("code/tiny/__pycache__/m.pyc"), 10);

        let recs = recommend(&cx(h, Os::Linux), &mut |_, _| {});
        let got: Vec<(String, Safety)> = recs
            .iter()
            .map(|r| (r.path.strip_prefix(h).unwrap().display().to_string().replace('\\', "/"), r.safety))
            .collect();
        assert_eq!(
            got,
            vec![
                (".cache".into(), Safety::Safe),
                ("code/rs/target".into(), Safety::Safe),
                ("code/web/node_modules".into(), Safety::LikelySafe),
            ]
        );
        assert_eq!(recs[2].size, 9000 + 10 + 4000);
        assert_eq!(recs[0].target, Target::Contents);
        assert!(recs.iter().all(|r| !r.reason.is_empty()));
        assert_eq!(recs.iter().map(|r| r.id).collect::<Vec<_>>(), [0, 1, 2]);
    }

    #[test]
    fn flags_only_old_installers_in_downloads() {
        let tmp = tempfile::tempdir().unwrap();
        let h = tmp.path();
        file(&h.join("Downloads/App.dmg"), 5000);
        file(&h.join("Downloads/setup.EXE"), 5000);
        file(&h.join("Downloads/report.pdf"), 5000);

        let mut c = cx(h, Os::Mac);
        let recs = recommend(&c, &mut |_, _| {});
        assert_eq!(recs.len(), 2, "pdfs are not installers");
        assert!(recs.iter().all(|r| r.category == DOWNLOADS && r.safety == Safety::LikelySafe));

        c.now = SystemTime::now(); // files are brand new
        assert!(recommend(&c, &mut |_, _| {}).is_empty());
    }

    #[test]
    fn macos_rules_cover_library_caches_and_review_backups() {
        let tmp = tempfile::tempdir().unwrap();
        let h = tmp.path();
        file(&h.join("Library/Caches/com.app/data"), 2000);
        file(&h.join("Library/Application Support/MobileSync/Backup/abc/Manifest.db"), 8000);
        // Library is never searched for dev folders.
        file(&h.join("Library/Thing/package.json"), 10);
        file(&h.join("Library/Thing/node_modules/a.js"), 8000);

        let recs = recommend(&cx(h, Os::Mac), &mut |_, _| {});
        let titles: Vec<_> = recs.iter().map(|r| (r.title.as_str(), r.safety)).collect();
        assert_eq!(titles, [("App caches", Safety::Safe), ("iPhone and iPad backups", Safety::ReviewFirst)]);
    }

    #[test]
    fn contents_target_lists_children_but_not_the_folder() {
        let tmp = tempfile::tempdir().unwrap();
        file(&tmp.path().join("c/a"), 1);
        file(&tmp.path().join("c/sub/b"), 1);
        let r = Recommendation {
            id: 0, path: tmp.path().join("c"), title: String::new(), category: CACHES, safety: Safety::Safe,
            reason: String::new(), target: Target::Contents, size: 2, files: 2,
        };
        let mut t = trash_targets(&r);
        t.sort();
        assert_eq!(t, vec![tmp.path().join("c/a"), tmp.path().join("c/sub")]);
    }
}
