# Veloce 技术架构与工程设计文档

> **项目名称**：Veloce  
> **架构目标**：最低系统占用 + 最高代码复用 + 洁净室纯自主实现 + 便携/安装双形态支持

---

## 1. 技术栈选型与资源占用对比

为了在 **安装包体积、冷启动速度、前台内存占用、后台驻留内存占用** 四个维度同时做到最优，Veloce 采用：

> **核心后端**：`Rust`（Workspace 架构） + `Tauri 2`  
> **前端界面**：`Svelte 5`（Runes 模式） + `TypeScript` + `Tailwind CSS v4`  
> **数据存储**：`SQLite`（`rusqlite` bundled WAL 模式）

### 为什么这套组合占用最低？

| 方案对比 | 安装包体积 | 前台打开内存 | 后台最小化内存 | 便携性 | 结论 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| Electron + React | 80~140 MB | 180~350 MB | 120~200 MB | 一般 | 捆绑整套 Chromium + Node，占用过高 |
| Kotlin Compose + JCEF | 120~200 MB | 250~500 MB | 150~300 MB | 支持 | JVM + 完整 JCEF 浏览器体积和内存极重 |
| Go + Flutter | 25~45 MB | 80~140 MB | 50~90 MB | 支持 | 渲染轻量，但跨语言胶水多、桌面原生窗体/网页登录较重 |
| Tauri 2 + Vue/React + Sidecar | 15~30 MB | 60~110 MB | 15~30 MB | 难做便携 | Sidecar 进程拆分增加 IPC 与分发复杂度 |
| **Veloce：Rust 单核心 + Tauri 2 + Svelte 5** | **10~20 MB** | **40~75 MB** | **10~20 MB（销毁 WebView）** | **原生绿色便携** | **无 JVM、无捆绑浏览器、无 VDOM、无 Sidecar，四项全优** |

**选择 Svelte 5 而非 React / Vue 的核心原因**：
1. **无虚拟 DOM 运行时开销**：下载器界面有大量高频刷新元素（实时网速曲线、多任务进度条、分片热力图），Svelte 5 编译为精准细粒度 DOM 更新，内存分配与 GC 抖动最低。
2. **极速重建**：开启「极致轻量模式」销毁 WebView 后，再次点击托盘需要重建界面。Svelte 5 + Tailwind v4 编译产物极小（JS < 40KB gzip），配合系统 WebView2 可在百毫秒内完成首屏渲染。

---

## 2. 总体工程架构与 Cargo Workspace 规划

将业务逻辑全部下沉到与 GUI 无关的独立 Rust 库 `veloce-core`，实现「一核多端」：

```text
veloce/
├── Cargo.toml                      # Rust Workspace 根配置
├── package.json                    # 前端工具链与脚本 (Vite + Svelte 5 + TS)
├── docs/                           # 产品规格、技术架构、实施路线图
│   ├── PRD.md
│   ├── ARCHITECTURE.md
│   └── ROADMAP.md
├── crates/
│   ├── veloce-core/                # 【核心库】无 GUI 依赖，可独立测试与无头运行
│   │   └── src/
│   │       ├── config/             # 配置模型、便携模式探测、路径治理
│   │       ├── db/                 # SQLite 连接池、迁移、DAO、FS 事务意图
│   │       ├── engine/             # 下载引擎抽象层 & 调度器
│   │       │   ├── traits.rs       # DownloadEngine / ProbeResult 统一契约
│   │       │   ├── scheduler.rs    # 任务队列、并发控制、令牌桶限速、计划限速
│   │       │   ├── http/           # 自研 HTTP/S 动态窃取分片 + 增量 SHA-256 + 慢尾竞速
│   │       │   ├── media/          # HLS/DASH 解析并发下载 + 托管 FFmpeg 无损合轨
│   │       │   └── torrent/        # 内嵌纯 Rust librqbit BitTorrent 引擎
│   │       ├── naming/             # 五级文件名解析、路径净化、批量模板、分类规则
│   │       ├── network/            # 作用域代理、系统代理检测、GitHub 镜像并发测速
│   │       ├── vault/              # AES-256-GCM 凭据保险箱 & 换机加密备份
│   │       ├── extensions/         # QuickJS (rquickjs) 沙箱运行时 & 权限守卫
│   │       ├── server/             # axum 本地 REST API + SSE + 浏览器扩展握手
│   │       ├── mcp/                # 原生 MCP Server (stdio / HTTP)
│   │       ├── verify/             # 异步文件 Hash 计算 & 归档自动解压
│   │       └── diagnostics/        # 脱敏日志与诊断 ZIP 生成
│   └── veloce-cli/                 # 【无头端】CLI 工具 & Headless Daemon / MCP 入口
├── src-tauri/                      # 【桌面壳】薄 Tauri 2 壳，仅负责系统与窗体能力
│   └── src/
│       ├── commands/               # Tauri IPC 命令转发到 veloce-core
│       ├── lifecycle.rs            # 冷启动 / 极致轻量模式 WebView 销毁与重建状态机
│       ├── tray.rs                 # 系统托盘与实时网速显示
│       ├── notify.rs               # Windows Toast 原地刷新进度条 & 跨平台通知
│       ├── power.rs                # 防休眠与完成后自动关机
│       ├── clipboard.rs            # 后台剪贴板链接/提取码监测
│       ├── login_window.rs         # Tauri 独立隔离 WebView 登录捕获 Cookie
│       └── main.rs / lib.rs
├── src/                            # 【前端】Svelte 5 + TypeScript + Tailwind CSS v4
│   ├── lib/
│   │   ├── api/                    # Tauri IPC / REST 双适配客户端（支持 WebUI 复用）
│   │   ├── stores/                 # Svelte 5 Runes 响应式状态
│   │   ├── styles/                 # 主题色板 + MD3 Motion Tokens
│   │   └── components/             # 原创轻量无依赖 UI 组件库
│   ├── views/                      # 任务页 / 新建弹窗 / 详情抽屉 / 扩展 / 保险箱 / 设置
│   └── App.svelte
└── extensions/
    ├── browser/                    # Veloce Connect (Manifest V3 浏览器伴侣扩展)
    └── resolvers/                  # 官方示例 JS 解析扩展 (如 GitHub Release 浏览等)
```

### Rust 工程红线
- 开启 Clippy 严格检查：`unwrap_used = "deny"`、`expect_used = "warn"`，所有运行时错误通过 `thiserror` 定义结构化 `VeloceError`。
- 所有磁盘 I/O 与哈希计算严禁阻塞 Tokio 异步工作线程（使用 `tokio::task::spawn_blocking` 或专用文件 I/O 通道）。
- 所有涉及外部文件路径的操作均经过 `naming::sanitize` 边界检查，阻断 `../` 路径穿越与非法字符。

---

## 3. 核心技术子系统设计

### 3.1 自研 HTTP/HTTPS 动态分片引擎（`engine/http`）

#### (1) 首字节预探测（Probe）
在创建任务前或新建弹窗输入防抖后触发：
- 发送 `Range: bytes=0-0` 的 `GET` 请求（比 `HEAD` 兼容性更好，很多网盘/CDN 拒绝 `HEAD` 或不返回 `Content-Range`）。
- 解析：
  - `206 Partial Content` + `Content-Range: bytes 0-0/<total>` → 支持多线程分片，精确获得 `total_size`。
  - `200 OK` + `Content-Length` → 不支持分片，自动降级单连接流式下载。
  - 提取强 `ETag`（非 `W/` 开头）、`Last-Modified`、`Date`、`Content-Disposition`、`Content-Type`、最终重定向 URL。

#### (2) 动态窃取分片调度器（Work-Stealing）
每个可分片任务维护一组有序 `Segment { id, start, current, end, status, sha256_state }`：
1. 初始按目标并发数 $N$ 与最小分片阈值（默认 `1 MiB`）切分区间，避免小文件开过多连接反而变慢。
2. 所有 Worker 通过 `pwrite`（Unix `write_all_at` / Windows `seek_write`）直接写入预分配或稀疏目标临时文件 `.vpart`，**零合并拷贝开销**（大文件不再翻倍占盘，也不出现额外合并卡顿）。
3. **动态窃取**：当某个 Worker 率先完成自己的分片时，调度器寻找剩余未下载字节数最大且超过 `2 * min_split_size` 的活跃分片，将其 `[current, end]` 从中点原子截断为 `[current, mid]` 与 `[mid + 1, end]`，空闲 Worker 立即接管后半段。
4. **慢尾竞速（Endgame）**：当整体进度 > 95% 且某个尾部连接速度连续 5 秒低于平均速度的 15% 时，允许额外派发 1 个竞速连接并行拉取剩余区间，先完成者提交并取消慢连接。
5. **分片级增量 SHA-256**：每个分片写入内存缓冲后同步 `hasher.update(&buf)`，区间完成时记录分片摘要到 SQLite；文件全部落盘后，若开启校验则在后台异步复核或于完成后校验全量摘要。
6. **全局与单任务限速**：采用层次化令牌桶（Global Bucket + Task Bucket），每次读流前向两级桶申请配额，平滑控制瞬时速率而不造成频繁超时。

### 3.2 便携模式与存储隔离（`config`）

启动时按以下优先级决定数据目录 `VELOCE_DATA_DIR`：
1. 环境变量 `VELOCE_DATA_DIR`（供 CLI/Docker/测试使用）。
2. 可执行文件同级目录存在 `portable.flag` 或 `data/` 文件夹 → **进入绿色便携模式**，所有 SQLite 数据库、日志、插件、托管 FFmpeg、Vault 密钥全部落在该 `data/` 目录内，不写系统 AppData 与注册表。
3. 否则进入标准安装模式：使用系统规范目录（Windows `%APPDATA%\Veloce`，macOS `~/Library/Application Support/Veloce`，Linux `~/.local/share/veloce`）。

### 3.3 数据库 Schema 设计（SQLite WAL 模式）

采用单库 WAL 模式 + `PRAGMA foreign_keys = ON` + `PRAGMA busy_timeout = 5000`，由版本号驱动的增量 Migration 管理：

```sql
-- 1. 主任务表（活跃、暂停、排队、失败、已完成统一状态机）
CREATE TABLE tasks (
    id              TEXT PRIMARY KEY,          -- ULID / UUIDv7（天然按时间有序）
    protocol        TEXT NOT NULL,             -- 'http' | 'hls' | 'dash' | 'bt'
    status          TEXT NOT NULL,             -- 'queued' | 'probing' | 'running' | 'paused' | 'merging' | 'completed' | 'failed'
    url             TEXT NOT NULL,             -- 原始输入链接
    resolved_url    TEXT,                      -- 重定向/插件解析后的实际地址
    filename        TEXT NOT NULL,             -- 最终落盘文件名
    save_dir        TEXT NOT NULL,             -- 目标目录
    temp_path       TEXT,                      -- 临时文件路径 (.vpart)
    total_bytes     INTEGER,                   -- NULL 表示未知大小
    downloaded_bytes INTEGER NOT NULL DEFAULT 0,
    max_connections INTEGER NOT NULL DEFAULT 8,
    speed_limit_bps INTEGER NOT NULL DEFAULT 0,-- 0 表示不限速
    etag            TEXT,                      -- 强 ETag 断点续传校验
    last_modified   TEXT,
    headers_json    TEXT,                      -- 加密或脱敏后的请求头配置
    referer         TEXT,
    extension_id    TEXT,                      -- 若由 JS 扩展创建则关联扩展 ID
    metadata_json   TEXT,                      -- 协议特有元数据 (HLS 轨道 / BT infohash / 文件列表)
    checksum_sha256 TEXT,                      -- 完成后或校验后的摘要
    error_code      TEXT,
    error_message   TEXT,
    priority        INTEGER NOT NULL DEFAULT 0,
    created_at      INTEGER NOT NULL,          -- Unix 毫秒时间戳
    updated_at      INTEGER NOT NULL,
    completed_at    INTEGER
);
CREATE INDEX idx_tasks_status_updated ON tasks(status, updated_at DESC);

-- 2. HTTP 分片持久化表（节流落盘，支持崩溃毫秒级恢复）
CREATE TABLE task_segments (
    task_id         TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    segment_idx     INTEGER NOT NULL,
    start_byte      INTEGER NOT NULL,
    current_byte    INTEGER NOT NULL,
    end_byte        INTEGER NOT NULL,
    state           TEXT NOT NULL,             -- 'pending' | 'active' | 'done'
    chunk_sha256    TEXT,
    PRIMARY KEY (task_id, segment_idx)
);

-- 3. 文件分类规则表
CREATE TABLE category_rules (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    extensions_json TEXT NOT NULL,             -- ["mp4","mkv","mov"]
    directory_mode  TEXT NOT NULL,             -- 'relative' | 'absolute'
    target_dir      TEXT NOT NULL,
    enabled         INTEGER NOT NULL DEFAULT 1,
    sort_order      INTEGER NOT NULL DEFAULT 0
);

-- 4. 定时限速计划表
CREATE TABLE speed_schedules (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    days_mask       INTEGER NOT NULL,          -- 位掩码 bit0=周一 ... bit6=周日
    start_minute    INTEGER NOT NULL,          -- 0..1439
    end_minute      INTEGER NOT NULL,
    download_bps    INTEGER NOT NULL,
    upload_bps      INTEGER NOT NULL,
    enabled         INTEGER NOT NULL DEFAULT 1
);

-- 5. 凭据保险箱表（payload 全量 AES-256-GCM 密文存储）
CREATE TABLE vault_accounts (
    id              TEXT PRIMARY KEY,
    platform        TEXT NOT NULL,             -- 例如 'github', 'bilibili', 'quark'
    label           TEXT NOT NULL,             -- 账号备注
    is_primary      INTEGER NOT NULL DEFAULT 0,
    nonce           BLOB NOT NULL,             -- 12-byte 随机 Nonce
    ciphertext      BLOB NOT NULL,             -- 加密后的 JSON { cookies, token, headers }
    created_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL
);

-- 6. 已安装 JS 扩展表
CREATE TABLE extensions (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    version         TEXT NOT NULL,
    source_url      TEXT,
    install_dir     TEXT NOT NULL,
    enabled         INTEGER NOT NULL DEFAULT 1,
    settings_json   TEXT NOT NULL DEFAULT '{}',
    permissions_json TEXT NOT NULL,
    installed_at    INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL
);

-- 7. 文件系统原子操作意图日志（防重命名/移动中途崩溃导致库与磁盘不一致）
CREATE TABLE pending_fs_intents (
    id              TEXT PRIMARY KEY,
    task_id         TEXT NOT NULL,
    op_type         TEXT NOT NULL,             -- 'rename' | 'move'
    src_path        TEXT NOT NULL,
    dst_path        TEXT NOT NULL,
    created_at      INTEGER NOT NULL
);

-- 8. 应用键值对配置表
CREATE TABLE preferences (
    key             TEXT PRIMARY KEY,
    value_json      TEXT NOT NULL,
    updated_at      INTEGER NOT NULL
);
```

### 3.4 极致轻量模式生命周期（`src-tauri/src/lifecycle.rs`）

```text
[Cold Start]
   ├── 静默自启开启? ──YES──▶ 不创建主 WebView，直接进入 [Headless Resident]
   └── NO ──▶ 创建主 WebView (隐藏状态) → 前端渲染就绪发出 `ui:ready` → 显示主窗体 → [Active UI]

[Active UI]
   ├── 用户点击关闭/最小化到托盘 (轻量模式开启)
   │      └── 保存窗体几何信息 (不含可见性) → 销毁主 WebView & 悬浮窗 → [Headless Resident]
   │          (Rust 核心引擎、SQLite、托盘网速、HTTP API、MCP、Toast 通知全部保持运行)
   └── 用户退出应用
          └── 优雅暂停任务、刷盘分片状态、释放防休眠锁 → 退出进程

[Headless Resident]
   └── 托盘左键 / 单实例二次激活 / 浏览器接管需确认弹窗 / 剪贴板点击
          └── 动态重建主 WebView → 监听 `ui:ready` → 立即同步当前快照并显示 → [Active UI]
```

### 3.5 开放 API、浏览器扩展协议与 MCP 接口

#### 本地 HTTP REST API（默认监听 `127.0.0.1:17890`，支持端口自动漂移）
- **安全鉴权**：桌面端启动时生成/持久化 256-bit 随机 Bearer Token（`X-Veloce-Token`），严格校验 `Host` 与来源，阻断网页脚本跨站伪造请求。
- **核心端点**：
  - `GET  /api/v1/health` — 健康检查、版本号、运行模式（浏览器扩展心跳探测）
  - `POST /api/v1/resolve` — 解析链接/整段分享文本（自动触发匹配 JS 扩展或 HTTP 预探测）
  - `POST /api/v1/tasks` / `POST /api/v1/tasks/batch` — 创建单个/批量任务
  - `GET  /api/v1/tasks` / `GET /api/v1/tasks/:id` — 查询列表与详情
  - `POST /api/v1/tasks/:id/{pause,resume,retry,cancel,rename,verify}` — 任务控制与安全操作
  - `DELETE /api/v1/tasks/:id` — 删除任务（`?deleteFile=true` 可移入回收站）
  - `GET  /api/v1/events` — SSE 实时推送流（250ms 节流合并速率与进度，极低 CPU 占用）
  - `POST /api/v1/extension/handoff` — 浏览器扩展接管提交（支持 `confirmRequired` 弹窗确认或静默入队，返回 `action: accepted | returned_to_browser` 触发扩展端 5 分钟根域名冷却）

#### 原生 MCP Server 工具清单（供 AI Agent 调用）
通过 `veloce-cli mcp`（stdio）或桌面端内置 `/mcp`（Streamable HTTP + Token 鉴权）暴露：
- `resolve_url`：解析任意下载链接或带提取码的分享文本，返回可选文件列表、大小与建议文件名。
- `create_task` / `batch_create_tasks`：基于解析结果或直链创建下载任务。
- `list_tasks` / `get_task_detail`：查询任务进度、速度、错误原因与保存路径。
- `control_task`：执行 `pause` / `resume` / `retry` / `delete` / `verify_hash`。
- `list_extensions`：查看当前已启用解析扩展及支持站点。

### 3.6 JS 扩展沙箱规范（`crates/veloce-core/src/extensions`）

基于 `rquickjs`（QuickJS）运行，单实例内存开销 < 2MB，超时强杀（默认 30s）：

```json
// manifest.json 示例
{
  "id": "veloce.github-browser",
  "name": "GitHub Release & Repo Resolver",
  "version": "1.0.0",
  "entry": "index.js",
  "matches": ["https://github.com/*"],
  "textPatterns": ["github\\.com/[\\w-]+/[\\w.-]+"],
  "permissions": {
    "hosts": ["api.github.com", "github.com"],
    "vault": ["github"],
    "ffmpeg": false
  }
}
```

宿主仅注入受控全局对象 `veloce`：
- `veloce.http.fetch(req)`：受 `permissions.hosts` 白名单校验，自动继承应用代理与镜像策略。
- `veloce.vault.getAccount(platform)`：受 `permissions.vault` 校验，仅返回授权平台凭证。
- `veloce.storage.{get,set}`：扩展私有 KV 持久化空间。
- `veloce.ffmpeg.remux({ inputs, output })`：受 `permissions.ffmpeg` 校验，安全参数白名单，禁止任意命令注入。

---

## 4. UI 视觉系统与动效 Token 规范（精致极简效率风）

- **设计语言**：Linear / Raycast 级精致极简桌面效率美学——深邃炭黑多层级表面（`#0B0C0F` 画布 / `#111318` 卡片 / `#171920` 浮层）与纯净雪白浅色模式双套精调，配合细腻 `1px` 微光描边、克制的强调色点缀、无边框一体化自定义标题栏与等宽数字（`tabular-nums`）杜绝数值抖动。
- **核心布局**：
  - 顶部一体化无边框拖拽标题栏（与侧边栏和主内容区自然融合）
  - 左侧精简导航栏（220px：全部任务 / 进行中 / 已完成 / 失败与暂停 + 底部实时网速 SVG 面积曲线与快捷限速）
  - 中间主任务流（搜索过滤 + 批量操作 + 失败任务置顶分组 + 紧凑任务卡片 + **多线程分片实时进度条带** + 常驻细滚动条）
  - 右侧按需滑出详情抽屉（分片实时热力分布、文件信息、一键 Hash 校验与预期比对、已完成单文件原地安全改名）
  - 弹簧动效新建任务弹窗（支持单链与批量模板 `{name}/{ext}/{date}/(01+1)`，输入防抖实时预探测真实文件名、大小与自动分类目录）
- **统一 CSS Motion Tokens**：
  ```css
  :root {
    --motion-enter: 220ms;
    --motion-exit: 150ms;
    --ease-enter: cubic-bezier(0.2, 0, 0, 1);
    --ease-exit: cubic-bezier(0.3, 0, 0.8, 0.15);
    --ease-spring: cubic-bezier(0.34, 1.4, 0.64, 1);
  }
  ```
- **前端渲染节流**：Rust 后端每 250ms 聚合一次任务进度快照推送至 Svelte，非变化字段零重绘，确保窗口打开时 CPU 占用 < 2%。
