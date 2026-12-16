# Tag Desktop Agent Guide

## Project Overview
- `tag-desktop` is a native, ultra-lightweight Windows system-tray utility written in Rust.
- It monitors Windows Virtual Desktops, lets users name and color-code each desktop, and updates the tray badge and optional corner overlay.
- Desktop state comes from `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops`.
- Direct desktop switching uses `IVirtualDesktopManagerInternal::SwitchDesktop` (isolated in `src/win32/virtual_desktop.rs`) with automatic fallback to `SendInput` (`Win+Ctrl+Left/Right` in `src/win32/hotkey.rs`) if the COM interface is unavailable on a Windows build.

## Build, Lint & Test Commands
- Target: `x86_64-pc-windows-msvc`. Install the x64 Rust toolchain, Visual Studio C++ Build Tools, and Windows SDK.
- Run build commands from the project root in an x64 Visual Studio Native Tools PowerShell prompt, as described in `CONTRIBUTING.md`.
- Check: `cargo check`
- Test: `cargo test`
- Lint: `cargo clippy --all-targets -- -D warnings`
- Release: `cargo build --release`
- Release executable target: **under 4 MB**. Measure the actual artifact; do not assume the target is met.

## Directory & Module Rules
```text
src/main.rs                    # single-instance mutex, watcher spawn, Win32 message loop
src/i18n.rs                    # English / Chinese localization strings
src/app/mod.rs                 # coordinator, event debounce, UI sync
src/app/actions.rs             # desktop topology matching, batch edit & switch helpers
src/app/updater.rs             # background release check & self-update flow
src/config/settings.rs         # %APPDATA%\tag-desktop\config.toml, palette & preferences
src/desktop/model.rs           # domain data
src/desktop/registry.rs        # virtual desktop registry parsing/writes & unique color assignment
src/desktop/watcher.rs         # registry notification worker
src/ui/icon_render.rs          # badge rendering
src/ui/overlay.rs              # overlay presentation state
src/ui/tray/mod.rs             # tray controller
src/ui/tray/icon.rs            # tray icon lifecycle
src/ui/tray/menu.rs            # tray context menu construction & commands
src/update/mod.rs              # GitHub release parsing, semver comparison, zip/sha256 verification
src/win32/autostart.rs         # startup registration
src/win32/dialog/mod.rs        # in-memory rename/color dialog & app icon setup
src/win32/dialog/controls.rs   # dialog row controls, color picker & scrolling
src/win32/dialog/layout.rs     # DPI-aware dialog layout geometry
src/win32/dialog/template.rs   # in-memory DLGTEMPLATE builder
src/win32/hotkey.rs            # fallback desktop switching input (Win+Ctrl+Left/Right)
src/win32/http.rs              # WinHTTP client & SHA-256 hashing
src/win32/overlay.rs           # layered corner overlay window
src/win32/registry.rs          # Win32 registry helpers
src/win32/virtual_desktop.rs   # COM direct virtual desktop switching
src/win32/window.rs            # hidden message-only window & tray host
```
- Keep supporting `mod.rs` files within `app/`, `config/`, `desktop/`, `ui/`, `ui/tray/`, `update/`, `win32/`, and `win32/dialog/`.
- **No source files in project root.** Root files are limited to `Cargo.toml`, `Cargo.lock`, `build.rs`, `AGENTS.md`, `CONTRIBUTING.md`, `LICENSE`, `README.md`, and `README_zh-CN.md` (plus asset/script directories such as `assets/app.ico`, `assets/poster_en.png`, `assets/poster_zh.png`, and `scripts/generate-poster.ps1`).
- Keep each `.rs` file focused, ideally about 120–150 lines; split helpers when it grows beyond that.
- Before creating or refactoring multiple files, show the updated directory tree first.

## Critical Engineering Invariants
- **Unsafe isolation:** Win32 `unsafe` calls belong only in `src/desktop/watcher.rs` and `src/win32/`. Never expose raw pointers, `HWND`, or `HKEY` to `app/` or `ui/`.
- **Event-driven only:** do not add polling or `thread::sleep` loops. Watch registry changes with `RegNotifyChangeKeyValue` and event handles; wake the main thread with `PostMessageW(WM_APP + 1)`.
- **GUID byte order:** `Data1` (`u32`), `Data2` (`u16`), and `Data3` (`u16`) are little-endian; `Data4` (8 bytes) is big-endian. Format uppercase as `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`.
- **Dialog alignment:** align every `DLGITEMTEMPLATE` header to a 4-byte `DWORD` boundary using `(offset + 3) & !3`.
- **No heavy UI dependencies:** do not add WinUI, WebView2, Qt, or egui.

## Verification & Blocker Policy
- Before finishing a task, run `cargo test` and `cargo clippy --all-targets -- -D warnings`; report actual output.
- Never conceal failing tests, Win32 edge cases, or skipped checks. State blockers and unverified Windows runtime behavior explicitly.
- Do not claim binary-size or runtime-memory targets without measuring the release build on Windows.
