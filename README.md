# Disk Cleanup

A personal, cross-platform (Windows, macOS, Linux) desktop app for finding large and duplicate files and moving them to the Trash / Recycle Bin.

Built with [Tauri 2](https://tauri.app): Rust core for fast scanning, TypeScript + Vite for the window.

## Develop

Prerequisites: Node 22+, Rust stable, and the [Tauri OS prerequisites](https://tauri.app/start/prerequisites/).

```sh
npm install
npm run tauri dev
```

## Install

Download the installer for your OS from the [Releases](../../releases) page:

| OS | File |
| --- | --- |
| Windows | `.msi` or `-setup.exe` |
| macOS (Intel + Apple Silicon) | `.dmg` |
| Linux | `.deb`, `.rpm` or `.AppImage` |

The builds are not code-signed. On first launch:
- **Windows:** SmartScreen may say "Windows protected your PC". Click *More info*, then *Run anyway*.
- **macOS:** the app is ad-hoc signed (no Apple Developer ID). Right-click the app, choose *Open*, then *Open* again (or run `xattr -dr com.apple.quarantine "/Applications/Disk Cleanup.app"`).

To scan your whole Mac, grant **Full Disk Access** in System Settings → Privacy & Security. After installing a new version, remove Disk Cleanup from that list and add it again.

## Make a release

1. Bump `version` in `src-tauri/tauri.conf.json` and `package.json`.
2. Push a tag: `git tag v0.1.0 && git push origin v0.1.0`.
3. The **Release** workflow builds all installers and attaches them to a draft release. Review it on GitHub and press *Publish*.

You can also run the workflow by hand from the Actions tab.

## Roadmap

1. Project setup and CI on all three OSes
2. Scanner: largest files + duplicates (size grouping, then content hash)
3. Review screen with safe delete to Trash
4. Installers for each OS via GitHub Actions
