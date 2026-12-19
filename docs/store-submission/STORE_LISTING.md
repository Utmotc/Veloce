# Veloce Connect 浏览器扩展商店上架资料（Edge Add-ons / Firefox AMO）

本目录包含上架 **Microsoft Edge Add-ons** 与 **Firefox Add-ons (AMO)** 所需的完整文案、权限审核说明、隐私政策与 300×300 商店徽标。

## 一、安装包产物

运行 `powershell -ExecutionPolicy Bypass -File scripts/package-extensions.ps1 -Version 0.9.0` 生成：

- **Microsoft Edge Add-ons**：`dist-release/store-packages/veloce-connect-edge-v0.9.0.zip`（Manifest V3，`service_worker`）
- **Firefox Add-ons (AMO)**：`dist-release/store-packages/veloce-connect-firefox-v0.9.0.zip`（Manifest V3，`background.scripts` + `browser_specific_settings.gecko`）
- **商店徽标（300×300 PNG）**：`docs/store-submission/store-logo-300x300.png`
- **扩展内图标**：`16×16`、`32×32`、`48×48`、`128×128`（位于 `extensions/browser/icons/`）

> 💡 上述压缩包也已随 **Veloce v0.9.0** 一并上传至 GitHub Releases：`https://github.com/Utmotc/Veloce/releases/tag/v0.9.0`。

---

## 二、商店基础信息（中 / 英）

| 字段 | 中文 | English |
| :--- | :--- | :--- |
| **扩展名称 / Name** | Veloce Connect | Veloce Connect |
| **版本号 / Version** | `0.9.0` | `0.9.0` |
| **分类 / Category** | 效率工具 / 下载管理 | Productivity / Download Tools |
| **主页 / Homepage** | `https://github.com/Utmotc/Veloce` | `https://github.com/Utmotc/Veloce` |
| **支持地址 / Support URL** | `https://github.com/Utmotc/Veloce/issues` | `https://github.com/Utmotc/Veloce/issues` |
| **搜索标签 / Tags** | 下载器, 多线程, 接管下载, 媒体嗅探, Veloce | downloader, download-manager, multi-thread, media-sniffer, veloce |

### 简短介绍（Short Description，≤ 132 字符）

- **中文**：将浏览器下载与网页媒体链接高速接管至 Veloce 桌面端，支持一键改用浏览器下载、可选站点冷却与 Alt+点击临时跳过。
- **English**：Hand off browser downloads and sniffed media links to the Veloce desktop downloader with instant return-to-browser control.

### 详细介绍（Detailed Description）

**中文版：**

Veloce Connect 是开源桌面下载器 **Veloce**（基于 Rust + Tauri v2 + Svelte 5）的官方浏览器配套扩展。

主要功能：
- **无缝下载接管**：在浏览器发起文件下载时自动唤起独立可拖动的 Veloce 下载面板，支持修改文件名、选择快捷目录标签与并发分片连接数。
- **取消不误触**：点击下载面板右上角关闭或按 `Esc` 即可直接取消下载，不再自动恢复浏览器原生下载；如需浏览器自带下载，可显式点击「改用浏览器下载」。
- **网页媒体嗅探**：被动识别当前标签页中的视频、音频、图片、压缩包、程序与文档资源，一键发送至 Veloce 下载。
- **本地离线安全**：所有通信仅限本机 `http://127.0.0.1` 回环接口，不连接任何第三方服务器，不含遥测或广告；桌面端未运行时会自动无感交还浏览器原生下载。
- **便捷快捷键**：按住 `Alt` 点击下载链接可临时绕过接管；支持站点白名单/黑名单规则与最小文件体积过滤。

> 注意：本扩展需配合 Veloce Windows 桌面端（https://github.com/Utmotc/Veloce/releases）使用。

**English version:**

Veloce Connect is the official companion extension for **Veloce**, an open-source multi-protocol desktop download manager built with Rust, Tauri v2, and Svelte 5.

Features:
- Automatically hands off browser downloads to a standalone draggable Veloce download panel without raising the main window.
- Closing the panel cancels the download cleanly; an explicit "Use browser download" button returns the task to the browser when desired.
- Passively sniffs media and downloadable resources on the active tab for one-click dispatch to Veloce.
- Hold `Alt` while clicking a link to bypass interception. Supports per-site glob rules and minimum file size filtering.
- Strictly local communication via `http://127.0.0.1` only. Zero telemetry, zero ads, and graceful fallback to native browser downloads when Veloce is offline.

---

## 三、权限审核说明（Reviewer Justification）

| 权限 | 审核说明（可粘贴至商店后台） |
| :--- | :--- |
| `downloads` | Intercepts newly started browser downloads to hand them off to the local Veloce desktop app, and resumes/returns them to the browser if the user chooses or if Veloce is offline. |
| `webRequest` | Passively reads HTTP response headers (`Content-Type`, `Content-Length`) on the active tab to list downloadable media/files inside the extension popup. Does not modify or block traffic. |
| `cookies` | When the user keeps "Forward Cookies" enabled, reads cookies strictly for the single target download URL and sends them only to the user's local Veloce instance on `http://127.0.0.1` so authenticated downloads succeed. |
| `contextMenus` | Adds a "使用 Veloce 下载" context menu item for links, images, video, and audio. |
| `storage` | Stores user preferences (port, rules, size filter, optional cooldown timestamps) locally via `chrome.storage.local`. |
| `tabs` / `activeTab` | Displays sniffed resources and cooldown status for the currently active tab. |
| `alarms` | Sends a lightweight periodic heartbeat to `http://127.0.0.1` to reflect live connection status. |
| `<all_urls>` | Needed so the user can download and sniff media from any website they visit. All data stays on the user's device. |

---

## 四、隐私政策（Privacy Policy）

- Veloce Connect **不收集、不存储、不上传** 任何用户个人信息、浏览历史、下载记录或 Cookie 至任何远程服务器。
- 所有请求（如健康检测、自动配对与任务移交）**仅在用户本机的 `http://127.0.0.1` 回环地址**上与 Veloce 桌面端通信。
- 本扩展不包含任何第三方统计、追踪脚本或广告 SDK，源码完全开源：https://github.com/Utmotc/Veloce

---

## 五、上架与后续启用步骤

### Microsoft Edge Add-ons（免费）
1. 登录 [Microsoft Partner Center](https://partner.microsoft.com/dashboard/microsoftedge/overview)。
2. 点击 **Create new extension**，上传 `dist-release/store-packages/veloce-connect-edge-v0.9.0.zip`。
3. 在 **Store listings** 中上传 `docs/store-submission/store-logo-300x300.png`、从 `docs/screenshots/` 选取截图，并粘贴上述介绍与隐私政策链接（可指向仓库内本文件 raw URL 或 GitHub 页面）。
4. 在 **Notes for certification** 粘贴上述权限说明，提交审核。

### Firefox Add-ons / AMO（免费）
1. 登录 [Mozilla Add-on Developer Hub](https://addons.mozilla.org/developers/)。
2. 点击 **Submit a New Add-on** → **On this site**，上传 `dist-release/store-packages/veloce-connect-firefox-v0.9.0.zip`。
3. 填写名称、介绍、分类、隐私声明及权限说明，上传图标与截图后提交审核。

### 审核通过后启用软件内安装按钮
打开 `src/lib/components/SettingsModal.svelte`，填入审核通过后的商店链接即可自动激活对应按钮：
```ts
const EDGE_STORE_URL = 'https://microsoftedge.microsoft.com/addons/detail/...';
const FIREFOX_STORE_URL = 'https://addons.mozilla.org/firefox/addon/...';
```
