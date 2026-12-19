export interface ChangelogEntry {
  version: string;
  date: string;
  tag: string;
  highlights: string[];
}

export const CHANGELOG_ENTRIES: ChangelogEntry[] = [
  {
    version: '0.10.0',
    date: '2026-12-19',
    tag: '当前版本',
    highlights: [
      '修复「自动跟随系统代理」不随代理软件开关切换的问题：现在每次请求、重试与更新检查都会实时读取系统代理状态，开代理自动走代理，关代理立即回退本机网络直连，无需重启或手动改为直连',
      '默认更新源改为随 Release 发布的静态清单 `latest.json`，通过内置 GitHub 镜像并发拉取并自动回退直链，不再调用 `api.github.com`，彻底避开 60 次/小时的 API 限流，国内直连也能检查更新',
      '`latest.json` 同时记录安装版与便携版资产，自动匹配当前运行模式对应的安装包及其 SHA-256；更新下载逐节点设置请求超时，镜像节点排序优化并继续支持 SHA-256 / Minisign 校验',
      '下载客户端在代理状态变化时自动重建连接池，旧代理连接不会继续拖累下载；设置页同步更新代理与更新机制说明',
    ],
  },
  {
    version: '0.9.3',
    date: '2026-12-19',
    tag: '历史版本',
    highlights: [
      '修复浏览器接管下载面板在请求超时或连接断开后报错 `Pending handoff not found or expired` 且无法关闭的严重 Bug',
      '关闭下载面板 / 按 `Esc` / `Alt+F4` 现已无条件关闭窗口，即使请求已过期也不会再卡死',
      '若请求超时后用户仍点击「高速下载」，自动回退为直接创建下载任务；后端补充 RAII 清理守卫并校验 channel 发送状态',
    ],
  },
  {
    version: '0.9.2',
    date: '2026-12-19',
    tag: '历史版本',
    highlights: [
      '升级在线更新为「一键下载校验并静默覆盖重启」：安装版通过 NSIS `/S /UPDATE /R /D=` 原地无感升级，便携版自动解压覆盖程序文件并保留 `data/` 与 `portable.flag`',
      '更新过程内置实时下载进度条、SHA-256 校验与自动重启状态提示，无需手动点击安装向导',
      '按运行模式自动匹配更新资产（安装版拉取 `-setup.exe`，便携版拉取 `-portable.zip`）',
    ],
  },
  {
    version: '0.9.1',
    date: '2026-12-19',
    tag: '历史版本',
    highlights: [
      '修复点击 GitHub Releases 下载链接时无法识别真实文件名的问题（自动解析 rscd / response-content-disposition 参数及重定向前原始路径，告别 UUID 文件名）',
      '修复 NSIS 安装程序图标仍显示默认图标的问题，重制标准多尺寸 DIB+PNG icon.ico 并配置 installerIcon',
    ],
  },
  {
    version: '0.9.0',
    date: '2026-12-19',
    tag: '历史版本',
    highlights: [
      '扩展工具页优化：缓存 FFmpeg 检测状态告别进页闪烁，新增托管版 FFmpeg 一键卸载功能',
      '新增「开机自动启动并静默到托盘」开关（Windows HKCU Run + --silent），开机后台驻留不弹窗',
      '浏览器接管页面精简重构：保留 Edge / Firefox / Chrome，预置商店一键安装入口（审核上线前暂禁用，Chrome 标注手动添加）',
      '新增设置「关于」页面，完整展示软件功能用途、核心优点与开源免责声明',
      '独立可拖动浏览器接管下载面板：关闭或按 Esc 直接取消下载（不再触发浏览器续传），并支持显式切换「改用浏览器下载」',
      '新增「取消下载后 5 分钟内不捕获同一网站」独立开关（默认关闭无冷却限制）',
      '桌面悬浮窗提供「横条进度」与「圆形鱼缸（双层动态水波）」两种样式，支持位置记忆、双击打开主窗口与统一毛玻璃右键菜单',
      '托盘图标、任务栏图标与浏览器扩展图标统一为浅色默认，并在深色 / 浅色模式切换时实时同步',
      '修复 GitHub Releases 直链预探测 HTTP 403 问题，接入真实 GitHub Releases 在线版本更新与 SHA-256 自动校验',
      '完善 Edge Add-ons / Firefox AMO 浏览器扩展商店提交包（含 16/32/48/128 图标与 300×300 商店徽标）',
    ],
  },
  {
    version: '0.1.1',
    date: '2026-12-19',
    tag: '稳定版',
    highlights: [
      '修复启动下载时因缺少 Tokio Runtime 上下文导致的闪退问题',
      '新增单实例 TCP 唤醒监听与托盘可用性检测，彻底解决后台进程残留与无法重开问题',
      '修复 Windows 右下角弹出 PowerShell 通知窗口的问题，改用应用独立通知标识',
      '修复切换悬浮窗引发的 WebView2 主线程重入卡死问题，独立「悬浮窗」设置分类',
    ],
  },
  {
    version: '0.1.0',
    date: '2026-12-18',
    tag: '首个发布',
    highlights: [
      '纯 Rust 多线程分片下载引擎（支持断点续传、工作窃取、Tail Racing）',
      '支持 HTTP/HTTPS、HLS/DASH 流媒体、BitTorrent 磁力/种子协议',
      '支持多主题色、浅色/深色/跟随系统、毛玻璃界面质感与定时限速',
      '内置浏览器扩展接管、本地 REST API、MCP 服务与加密凭据保险箱',
    ],
  },
];
