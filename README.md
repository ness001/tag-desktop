# Tag Desktop

A lightweight Windows system-tray app that lets you name, color-code, and quickly spot which virtual desktop you are on.

![Tag Desktop](assets/poster_en.png)

## Install

1. Download the latest `tag-desktop-v*-windows-x64.zip` from the [Releases](../../releases/latest) page.
2. Unzip `tag-desktop.exe` anywhere on your PC and double-click it to run.
3. Look for the colored badge icon in your Windows system tray (notification area).

*(Tip: Pin the icon to your taskbar tray so you can always see your current desktop at a glance.)*

## How to Use

- **See your current desktop:** The tray icon shows your active desktop's color and either its number (`1`, `2`, ...) or first letter. Switching desktops also flashes a subtle corner overlay with the desktop name.
- **Rename & recolor desktops:** Double-click the tray icon — or right-click it and select **Edit Desktop Names & Colors...** — to customize every virtual desktop.
- **Switch desktops:** Right-click the tray icon and click any desktop in the list.
- **Customize tray & overlay:** Right-click the tray icon to:
  - Toggle **Pin Overlay** to keep the corner overlay visible all the time (saved as `keep_overlay` in config).
  - Choose **Overlay Position** (Top Left, Top Right, Bottom Left, Bottom Right, Center).
  - Choose **Badge Mode** (Desktop Number or Name Initial).
  - Enable **Start with Windows** so Tag Desktop launches automatically at sign-in.

Your settings are saved automatically to `%APPDATA%\tag-desktop\config.toml`. You can open or reload the file anytime from the tray menu.

## Requirements

- Windows 10 or Windows 11 (64-bit)

## Contributing

Want to build from source or contribute? See [CONTRIBUTING.md](CONTRIBUTING.md).
