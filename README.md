# Tag Desktop

A native Windows tray utility for naming and color-coding virtual desktops. Desktop state is read from the current user's Windows registry; the app does not use undocumented virtual-desktop COM interfaces.

## Tray settings

Right-click the notification-area icon to choose **Badge Mode** (desktop number or name initial) and **Overlay Position** (one of the four screen corners). The position applies both when the corner overlay is pinned on and when it appears briefly after switching desktops with the overlay toggle off. These selections are saved to the app configuration automatically.

## Requirements

- Windows 10/11, x64
- Rust stable with the `x86_64-pc-windows-msvc` target
- Visual Studio 2022 C++ Build Tools and a Windows SDK

Install the target once if needed:

```powershell
rustup target add x86_64-pc-windows-msvc
```

Run the following commands in an x64 Visual Studio Native Tools PowerShell prompt (or a PowerShell environment with the MSVC and Windows SDK `PATH`, `LIB`, and `INCLUDE` variables configured):

```powershell
# Build the optimized Windows app
cargo build --release --target x86_64-pc-windows-msvc

# Start it as a separate process; the app runs in the system tray
Start-Process -FilePath ".\target\x86_64-pc-windows-msvc\release\tag-desktop.exe"
```

To build and start it from a separate PowerShell terminal, open another x64 Native Tools PowerShell window, change to this project directory, and run the same commands. The app is a tray utility, so it may not open a conventional main window; use its notification-area icon to open the menu.

## Development checks

```powershell
cargo fmt --all -- --check
cargo test --target x86_64-pc-windows-msvc
cargo clippy --all-targets --target x86_64-pc-windows-msvc -- -D warnings
cargo check --target x86_64-pc-windows-msvc
```

## CI and releases

GitHub Actions runs the Windows x64 checks and release build on pushes to `main` and pull requests. After the checks pass on a `main` push, it publishes the built executable as a ZIP with a SHA-256 checksum under the repository's Releases page. Releases are private while the repository is private.

The first release is `v0.1.0`; later releases increment the highest existing stable tag's patch number. Release tags are independent of the package version in `Cargo.toml`. A failed run can be rerun from the Actions page. Release jobs are serialized, but GitHub queues at most 100 waiting jobs and does not guarantee their chronological order; canceled or failed runs need manual intervention.
