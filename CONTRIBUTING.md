# Contributing to Tag Desktop

Thanks for your interest in contributing to Tag Desktop!

## Architecture Notes

- `tag-desktop` is a native, lightweight Windows system-tray utility written in Rust.
- Virtual desktop state is read from the current user's Windows registry (`HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops`).
- Direct desktop switching uses `IVirtualDesktopManagerInternal::SwitchDesktop` (`src/win32/virtual_desktop.rs`) with automatic fallback to `SendInput` (`Win+Ctrl+Left/Right` in `src/win32/hotkey.rs`) if the COM interface is unavailable on a Windows build.

## Requirements

- Windows 10/11, x64
- Rust stable with the `x86_64-pc-windows-msvc` target
- Visual Studio 2022 C++ Build Tools and a Windows SDK

Install the target once if needed:

```powershell
rustup target add x86_64-pc-windows-msvc
```

## Building and Running Locally

Run the following commands from the repository root in an x64 Visual Studio Native Tools PowerShell prompt (or a PowerShell environment with the MSVC and Windows SDK `PATH`, `LIB`, and `INCLUDE` variables configured):

```powershell
# Build the optimized Windows app
cargo build --release --target x86_64-pc-windows-msvc

# Start it as a separate process; the app runs in the system tray
Start-Process -FilePath ".\target\x86_64-pc-windows-msvc\release\tag-desktop.exe"
```

Because Tag Desktop is a tray utility, it does not open a conventional main window. Use its notification-area icon to open the menu or double-click it to open the desktop editor.

## Development Checks

Run all checks before opening a pull request:

```powershell
cargo fmt --all -- --check
cargo test --target x86_64-pc-windows-msvc
cargo clippy --all-targets --target x86_64-pc-windows-msvc -- -D warnings
cargo check --target x86_64-pc-windows-msvc
```

## CI and Releases

GitHub Actions (`.github/workflows/ci-release.yml`) runs the Windows x64 formatting, test, Clippy, check, and release build steps on pushes to `main` and on pull requests.

After all checks pass on a push to `main`, the workflow automatically:
1. Allocates the next semantic version tag (`v0.1.0` initially, then incrementing the highest existing `vX.Y.Z` patch version).
2. Packages `tag-desktop.exe` into `tag-desktop-<tag>-windows-x64.zip` with a matching `.sha256` checksum.
3. Verifies the uploaded release assets byte-for-byte and publishes the GitHub Release.

Release tags are independent of the package version in `Cargo.toml`. Failed release runs can be safely rerun from the Actions tab.
