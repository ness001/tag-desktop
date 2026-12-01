# Tag Desktop Agent Guide

## Project Overview
- `tag-desktop` is a native, ultra-lightweight Windows system-tray utility written in Rust.
- It monitors Windows Virtual Desktops, lets users name and color-code each desktop, and updates the tray badge and optional corner overlay.
- **Core constraint:** use no undocumented COM interfaces, including `IVirtualDesktopManagerInternal`.
- Desktop state comes only from `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops`.

## Build, Lint & Test Commands
- Target: `x86_64-pc-windows-msvc`. Install the x64 Rust toolchain, Visual Studio C++ Build Tools, and Windows SDK.
- Run build commands from the project root in an x64 Visual Studio Native Tools PowerShell prompt, as described in `README.md`.
- Check: `cargo check`
- Test: `cargo test`
- Lint: `cargo clippy --all-targets -- -D warnings`
- Release: `cargo build --release`
- Release executable target: **under 4 MB**. Measure the actual artifact; do not assume the target is met.

## Directory & Module Rules
```text
src/main.rs                    # single-instance mutex, watcher spawn, Win32 message loop
src/app.rs                     # coordinator, event debounce, UI sync
src/config/settings.rs         # %APPDATA%\tag-desktop\config.toml
src/desktop/model.rs           # domain data
src/desktop/registry.rs        # virtual desktop registry parsing/writes
src/desktop/watcher.rs         # registry notification worker
src/ui/icon_render.rs          # badge rendering
src/ui/tray.rs                 # tray icon and menu
src/ui/overlay.rs              # overlay presentation state
src/win32/autostart.rs         # startup registration
src/win32/dialog.rs            # in-memory rename/color dialog
src/win32/hotkey.rs            # desktop switching input
```
- Keep supporting `mod.rs` files within `config/`, `desktop/`, `ui/`, and `win32/`.
- **No source files in project root.** Root files are limited to `Cargo.toml`, `build.rs`, `AGENTS.md`, and `README.md` (plus required asset directories/files such as `assets/default.ico`).
- Keep each `.rs` file focused, ideally about 120–150 lines; split helpers when it grows beyond that.
- Before creating or refactoring multiple files, show the updated directory tree first.

## Critical Engineering Invariants
- **Unsafe isolation:** Win32 `unsafe` calls belong only in `src/desktop/watcher.rs` and `src/win32/`. Never expose raw pointers, `HWND`, or `HKEY` to `app.rs` or `ui/`.
- **Event-driven only:** do not add polling or `thread::sleep` loops. Watch registry changes with `RegNotifyChangeKeyValue` and event handles; wake the main thread with `PostMessageW(WM_APP + 1)`.
- **GUID byte order:** `Data1` (`u32`), `Data2` (`u16`), and `Data3` (`u16`) are little-endian; `Data4` (8 bytes) is big-endian. Format uppercase as `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`.
- **Dialog alignment:** align every `DLGITEMTEMPLATE` header to a 4-byte `DWORD` boundary using `(offset + 3) & !3`.
- **No heavy UI dependencies:** do not add WinUI, WebView2, Qt, or egui.

## Verification & Blocker Policy
- Before finishing a task, run `cargo test` and `cargo clippy --all-targets -- -D warnings`; report actual output.
- Never conceal failing tests, Win32 edge cases, or skipped checks. State blockers and unverified Windows runtime behavior explicitly.
- Do not claim binary-size or runtime-memory targets without measuring the release build on Windows.
