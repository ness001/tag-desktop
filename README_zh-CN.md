# Tag Desktop

[English](README.md) | **简体中文**

一款超轻量的 Windows 系统托盘小工具，支持为每个虚拟桌面自定义名称与专属颜色，一眼识别当前所在桌面。

![Tag Desktop](assets/poster_zh.png)

## 安装方法

1. 前往 [Releases](../../releases/latest) 页面下载最新的 `tag-desktop-v*-windows-x64.zip`。
2. *（可选）* 在 PowerShell 中核对 `.sha256` 校验文件：
   ```powershell
   (Get-FileHash .\tag-desktop-v*-windows-x64.zip -Algorithm SHA256).Hash.ToLower()
   ```
3. 将 `tag-desktop.exe` 解压到任意目录，双击即可运行（单文件免安装）。
   - 由于程序未使用付费商业代码签名证书，首次运行时 Windows Defender SmartScreen 可能会提示 **“Windows 已保护你的电脑”**，点击 **更多信息** → **仍要运行** 即可。
4. 在 Windows 右下角系统托盘（通知区域）查看带颜色的桌面图标。

*（提示：建议将图标拖到任务栏常驻显示区域，随时一眼看清当前虚拟桌面。）*

## 使用说明

- **查看当前桌面：** 托盘图标会实时显示当前虚拟桌面的颜色，以及桌面序号（`1`、`2`...）或名称首字。切换虚拟桌面时，屏幕还会短暂浮现桌面名称提示。
- **重命名与配色：** 双击托盘图标（或右键选择 **编辑桌面名称与颜色...**），即可批量修改所有虚拟桌面的名称与颜色。
- **快速切换桌面：** 右键点击托盘图标，直接点击列表中的任意桌面即可切换。
- **个性化设置：** 右键托盘菜单支持：
  - **固定浮层：** 让桌面名称浮层常驻显示（对应配置项 `keep_overlay`）。
  - **浮层位置：** 支持左上角、右上角、左下角、右下角、居中。
  - **图标模式：** 支持显示“桌面序号”或“名称首字”。
  - **语言 / Language：** 支持跟随系统、English、简体中文。
  - **开机自启：** 登录 Windows 时自动启动 Tag Desktop。
  - **检查更新...：** 自动校验 SHA-256 并更新到最新版本。

所有配置自动保存在 `%APPDATA%\tag-desktop\config.toml`，可随时通过托盘菜单打开或重新加载。

## 系统要求

- Windows 10 或 Windows 11（64 位）

## 参与贡献

如需从源码构建或提交 PR，请参阅 [CONTRIBUTING.md](CONTRIBUTING.md)。

## 开源协议

基于 [MIT License](LICENSE) 开源发布。
