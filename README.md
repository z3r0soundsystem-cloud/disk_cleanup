# Disk Cleanup

A personal, cross-platform (Windows, macOS, Linux) desktop app for finding large and duplicate files and moving them to the Trash / Recycle Bin.

Built with [Tauri 2](https://tauri.app): Rust core for fast scanning, TypeScript + Vite for the window.

## Develop

Prerequisites: Node 22+, Rust stable, and the [Tauri OS prerequisites](https://tauri.app/start/prerequisites/).

```sh
npm install
npm run tauri dev
```

## Roadmap

1. Project setup and CI on all three OSes
2. Scanner: largest files + duplicates (size grouping, then content hash)
3. Review screen with safe delete to Trash
4. Installers for each OS via GitHub Actions
