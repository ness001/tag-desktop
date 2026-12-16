# Tag Desktop

**English** | [简体中文](README_zh-CN.md)

A lightweight Windows system-tray app that lets you name, color-code, and quickly spot which virtual desktop you are on.

![Tag Desktop](assets/poster_en.png)

## Install

1. Download the latest `tag-desktop-v*-windows-x64.zip` from the [Releases](../../releases/latest) page.
2. *(Optional)* Verify the download against its `.sha256` checksum file in PowerShell:
   ```powershell
   (Get-FileHash .\tag-desktop-v*-windows-x64.zip -Algorithm SHA256).Hash.ToLower()
   ```
3. Unzip `tag-desktop.exe` anywhere on your PC and double-click it to run.
   - Because the executable is not signed with a paid code-signing certificate, Windows Defender SmartScreen may show **"Windows protected your PC"** on first launch. Click **More info** → **Run anyway**.
4. Look for the colored badge icon in your Windows system tray (notification area).

*(Tip: Pin the icon to your taskbar tray so you can always see your current desktop at a glance.)*

## How to Use

- **See your current desktop:** The tray icon shows your active desktop's color and either its number (`1`, `2`, ...) or first letter. Switching desktops also flashes a subtle overlay with the desktop name.
- **Rename & recolor desktops:** Double-click the tray icon — or right-click it and select **Edit Desktop Names & Colors...** — to customize every virtual desktop.
- **Switch desktops:** Right-click the tray icon and click any desktop in the list.
- **Customize tray & overlay:** Right-click the tray icon to:
  - Toggle **Pin Overlay** to keep the overlay visible all the time (saved as `keep_overlay` in config).
  - Choose **Overlay Position** (Top Left, Top Right, Bottom Left, Bottom Right, Center).
  - Choose **Badge Mode** (Desktop Number or Name Initial).
  - Choose **Language** (Auto, English, or 简体中文).
  - Enable **Start with Windows** so Tag Desktop launches automatically at sign-in.
  - Click **Check for Updates...** to verify and install new releases automatically.

Your settings are saved automatically to `%APPDATA%\tag-desktop\config.toml`. You can open or reload the file anytime from the tray menu.

## Requirements

- Windows 10 or Windows 11 (64-bit)

## Contributing

Want to build from source or contribute? See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

Released under the [MIT License](LICENSE).
