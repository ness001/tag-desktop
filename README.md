# Tag Desktop

**English** | [简体中文](README_zh-CN.md)

A lightweight Windows tray app to name, color-code, spot, and save/restore window layouts across virtual desktops.

![Tag Desktop](assets/poster_en.png)

## Install

1. Download the latest `tag-desktop-v*-windows-x64.zip` from [Releases](../../releases/latest).
2. Unzip it and double-click `tag-desktop.exe`.
   - If Windows shows **"Windows protected your PC"**, click **More info** → **Run anyway**.
3. Look for the colored icon in your system tray (bottom-right).

*(Tip: Pin the icon to your taskbar so you can always see it.)*

## How to Use

- **See your current desktop:** The tray icon shows your active desktop's color and number (`1`, `2`, ...) or first letter. Switching desktops also shows a brief overlay with the desktop name.
- **Switch desktops:** Right-click the tray icon and pick a desktop from the list.
- **Save & restore window layout:** Right-click the tray icon and click **Save Layout** to remember which windows belong on each desktop. Double-click the tray icon (or pick **Restore Layout**) to move them back.
- **Settings:** Right-click the tray icon and click **Settings...** to:
  - Rename and pick colors for every virtual desktop.
  - Choose **Badge Mode** (Desktop Number or Name Initial).
  - Choose **Overlay Position** (Center by default, or any corner) and **Pin Overlay**.
  - Choose **Language** (Auto, English, or 简体中文).
  - Turn on **Start with Windows**.
- **Updates & config:** Right-click the tray icon to **Check for Updates...**, **Open Config File**, or **Reload Config**.

Settings are saved to `%APPDATA%\tag-desktop\config.toml`.

## Requirements

- Windows 10 or Windows 11 (64-bit)

## Contributing

Want to build from source or contribute? See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

Released under the [MIT License](LICENSE).
