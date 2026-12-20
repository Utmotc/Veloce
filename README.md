<div align="center">

<img src="public/icons/Veloce_light.png" alt="Veloce Logo" width="112" />

# Veloce

**轻量、高速、现代化的 Windows 多协议桌面下载器**

基于 **Rust + Tauri v2 + Svelte 5** 构建 · 多线程分片下载 · 浏览器无缝接管 · 毛玻璃桌面 UI

<p>
  <a href="https://github.com/Utmotc/Veloce/releases/latest">
    <img src="https://img.shields.io/github/v/release/Utmotc/Veloce?color=2563eb&label=Release" alt="Latest Release" />
  </a>
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-0078d4" alt="Windows" />
  <img src="https://img.shields.io/badge/Rust-1.80%2B-dea584?logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/Tauri-v2-24c8db?logo=tauri&logoColor=white" alt="Tauri v2" />
  <img src="https://img.shields.io/badge/Svelte-5-ff3e00?logo=svelte&logoColor=white" alt="Svelte 5" />
  <a href="LICENSE">
    <img src="https://img.shields.io/github/license/Utmotc/Veloce?color=16a34a" alt="License" />
  </a>
</p>

[官网下载](https://veloce.cc.cd) · [下载最新版](https://github.com/Utmotc/Veloce/releases/latest) · [功能特性](#-核心特性) · [界面预览](#-界面预览) · [浏览器扩展安装](#-浏览器扩展安装) · [本地构建](#-从源码构建)

</div>

---

## ✨ 核心特性

- **⚡ 纯 Rust 多线程分片引擎**
  支持 HTTP/HTTPS 断点续传、动态工作窃取与 Tail Racing 尾部竞速；内置令牌桶限速（全局 / 单任务 / 定时计划）与 SHA-256 分片完整性校验。
- **🎬 多协议全面支持与按需 FFmpeg**
  原生支持 **HTTP/HTTPS**、**HLS (`.m3u8`) / DASH (`.mpd`)** 流媒体抓取与 FFmpeg 无损混流封装（支持一键安装/卸载托管版 FFmpeg，状态缓存无闪烁）、**BitTorrent** 磁力链接与 `.torrent` 种子选择性下载。
- **🧩 浏览器扩展无缝接管**
  内置 Manifest V3 浏览器扩展（Edge / Chrome），在浏览器发起下载时自动拦截并弹出**独立可拖动下载面板**（无需唤起主窗口）；关闭或按 `Esc` 直接取消下载，不再误触浏览器续传。支持「取消下载后 5 分钟内不捕获同一网站」独立开关（默认关闭无冷却）。
- **🫧 双样式桌面悬浮窗**
  提供**横条进度**（向右填满）与**圆形鱼缸**（双层动态水波）两种样式，支持位置记忆、透明度调节、**双击打开主窗口**与统一毛玻璃风格右键菜单。
- **📁 快捷目录标签与智能分类**
  可自定义多个快捷下载目录标签，在新建面板一键切换，并与按扩展名自动分类规则无缝协同；未完成任务删除移入回收站时仅清理临时分片，绝不误删同名已有文件。
- **🎨 精致毛玻璃 UI 与后台静默驻留**
  整窗浅色 / 深色 / 跟随系统毛玻璃材质，18px 统一圆角，可拖动自适应宽度的侧边栏（图标悬停动效由 Anime.js 驱动），支持**开机自动启动并静默到托盘**（每次启动自动校验并修复自启注册表项，更新后路径变化也能自动校正）；托盘图标与任务栏图标随深浅主题实时同步。
- **🌐 系统代理自动跟随**
  默认「自动跟随系统代理」会在每次请求、重试与更新检查时实时读取系统代理开关：打开代理软件自动走代理，关闭后立即回退本机网络直连，无需重启或手动切换模式；代理变化时自动重建连接池。
- **🔄 一键静默自动更新**
  默认从随 Release 发布的静态清单 `latest.json` 检查更新，内置 GitHub 镜像节点并发加速并自动回退直链，**不调用 `api.github.com`、不受 60 次/小时 API 限流影响**，国内直连也可用；自动按安装版 / 便携版匹配对应资产、实时显示下载进度并校验 SHA-256，校验通过后直接静默覆盖并自动重启（无需手动运行安装向导）。安装脚本只等待安装器本身、核对安装后的版本号并确保新版本被启动；若安装失败会记录日志并重新打开现有版本，不再静默退出。
- **🔐 凭据保险箱 & 自动化生态**
  支持 AES-256-GCM 加密凭据保险箱与无痕隔离登录窗口捕获 Cookie；内置本地 REST API、MCP 服务（HTTP / stdio）、Webhook HMAC 回调与下载完成脚本钩子。

---

## 🖼️ 界面预览

| 浅色毛玻璃主界面 | 深色毛玻璃主界面 |
| :---: | :---: |
| <img src="docs/screenshots/main-light.png" alt="浅色模式主界面" width="100%" /> | <img src="docs/screenshots/main-dark.png" alt="深色模式主界面" width="100%" /> |

| 精简新增下载面板 | 悬浮窗设置（圆形鱼缸水波预览） |
| :---: | :---: |
| <img src="docs/screenshots/new-task.png" alt="新增下载面板" width="100%" /> | <img src="docs/screenshots/settings-orb.png" alt="悬浮窗设置" width="100%" /> |

| 浏览器接管设置 | 关于页面 |
| :---: | :---: |
| <img src="docs/screenshots/settings-browser.png" alt="浏览器接管设置" width="100%" /> | <img src="docs/screenshots/settings-about.png" alt="关于页面" width="100%" /> |

---

## 📦 下载与安装

前往 [Veloce 官网](https://veloce.cc.cd) 直接下载最新 Windows x64 构建（服务器直链，国内直连、无需代理，与 GitHub Releases 同步更新）；也可以前往 [GitHub Releases](https://github.com/Utmotc/Veloce/releases/latest) 获取：

- **安装版（推荐）**：`Veloce_0.10.3_x64-setup.exe`
- **便携版**：`Veloce-0.10.3-win64-portable.zip`（内含 `portable.flag`，配置、SQLite 数据库与凭据保险箱均保存在程序目录旁）
- **浏览器扩展商店包**：`veloce-connect-edge-v0.9.1.zip`（Edge Add-ons） / `veloce-connect-firefox-v0.9.1.zip`（Firefox AMO，位于 [v0.9.1 Release](https://github.com/Utmotc/Veloce/releases/tag/v0.9.1)，扩展无改动时不重复打包）
- **校验文件**：`SHA256SUMS.txt`

> 💡 **校验文件完整性（PowerShell）**：
> ```powershell
> Get-FileHash .\Veloce_0.10.3_x64-setup.exe -Algorithm SHA256
> ```

---

## 🌐 浏览器扩展安装

Veloce 自带位于安装目录 `extensions/browser` 的 Manifest V3 扩展，支持 **Edge / Chrome / Brave / Vivaldi** 等 Chromium 内核浏览器：

1. 在 Veloce 中打开 **设置 → 浏览器接管**，点击 **「打开扩展文件夹」**。
2. 在浏览器地址栏打开 `edge://extensions` 或 `chrome://extensions`，开启右上角 **「开发者模式」**。
3. 点击 **「加载解压缩的扩展」**，选择刚刚打开的 `extensions/browser` 目录。
4. 扩展启动后会自动发现并配对本地 Veloce 桌面端，无需手动粘贴 Token。

**快捷技巧**：
- **按住 `Alt` 点击下载链接**：临时绕过接管，直接使用浏览器下载。
- **点击弹窗右上角关闭或按 `Esc`**：直接取消本次下载请求，浏览器不会再次下载。
- **点击左下角「改用浏览器下载」**：交还给浏览器原生下载。

---

## 🛠️ 从源码构建

### 环境要求

- **Node.js** 20+
- **Rust** 1.80+（MSVC 工具链）
- **Windows 10/11**（需已安装 WebView2 Runtime）

### 开发与构建命令

```powershell
# 1. 安装前端依赖
npm install

# 2. 启动桌面开发预览（如果路径含中文，建议指定 ASCII 编译缓存目录）
$env:CARGO_TARGET_DIR = "$env:LOCALAPPDATA\veloce-target"
npm run tauri:dev

# 3. 类型检查与前端构建
npx svelte-check --tsconfig ./tsconfig.json
npm run build

# 4. 运行 Rust 测试与静态检查
cargo test --workspace
cargo clippy --workspace --all-targets

# 5. 构建 Release CLI、NSIS 安装包与便携版（仅在扩展有改动时执行 package-extensions.ps1）
cargo build --release --bin veloce-cli
npm run tauri:build
powershell -ExecutionPolicy Bypass -File scripts/package-release.ps1 -Version 0.10.3
python scripts/verify-release.py
```

`package-release.ps1` 会自动生成 `dist-release/latest.json`（汇总安装版 / 便携版下载地址、大小与 SHA-256，并附带 `docs/release-notes/v<版本>.md` 更新说明）；GitHub Actions 在签名后会刷新该清单并随 Release 一起上传，无需再手工维护更新源。

---

## 🗂️ 项目结构

```text
Veloce/
├── crates/
│   ├── veloce-core/       # 纯 Rust 下载核心（HTTP / HLS / DASH / BT、数据库、限速、API/MCP、更新器、保险箱）
│   └── veloce-cli/        # 命令行工具与 MCP stdio 入口
├── src-tauri/             # Tauri v2 桌面壳（托盘、主题同步图标、悬浮窗、独立接管窗口、通知、单实例）
├── src/                   # Svelte 5 + Tailwind v4 前端界面
│   └── lib/components/    # 主界面、侧边栏、任务卡片、详情浮层、设置中心、悬浮窗与接管窗口
├── extensions/
│   ├── browser/           # Chromium Manifest V3 浏览器接管与资源嗅探扩展
│   └── resolvers/         # 内置 JS 解析扩展（GitHub Release 等）
├── scripts/               # 打包、校验、UI 与桌面端冒烟测试脚本
├── docs/
│   ├── screenshots/       # README 高清界面截图
│   └── store-submission/  # Edge / Firefox 扩展商店上架文案与 300×300 徽标
└── README.md
```

---

## 📄 开源协议

本项目基于 [MIT License](LICENSE) 开源。
