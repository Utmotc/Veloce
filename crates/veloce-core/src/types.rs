use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskProtocol {
    Http,
    Hls,
    Dash,
    Bt,
}

impl TaskProtocol {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Hls => "hls",
            Self::Dash => "dash",
            Self::Bt => "bt",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "hls" => Self::Hls,
            "dash" => Self::Dash,
            "bt" => Self::Bt,
            _ => Self::Http,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskStatus {
    Queued,
    Probing,
    Running,
    Paused,
    Merging,
    Completed,
    Failed,
}

impl TaskStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Probing => "probing",
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Merging => "merging",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "queued" => Self::Queued,
            "probing" => Self::Probing,
            "running" => Self::Running,
            "paused" => Self::Paused,
            "merging" => Self::Merging,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            _ => Self::Paused,
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(self, Self::Queued | Self::Probing | Self::Running | Self::Merging)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SegmentState {
    Pending,
    Active,
    Done,
}

impl SegmentState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Active => "active",
            Self::Done => "done",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "active" => Self::Active,
            "done" => Self::Done,
            _ => Self::Pending,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentRecord {
    pub task_id: String,
    pub segment_idx: u32,
    pub start_byte: u64,
    pub current_byte: u64,
    pub end_byte: u64,
    pub state: SegmentState,
    pub chunk_sha256: Option<String>,
}

impl SegmentRecord {
    pub fn total_len(&self) -> u64 {
        if self.end_byte >= self.start_byte {
            self.end_byte - self.start_byte + 1
        } else {
            0
        }
    }

    pub fn downloaded_len(&self) -> u64 {
        self.current_byte.saturating_sub(self.start_byte)
    }

    pub fn remaining_len(&self) -> u64 {
        self.total_len().saturating_sub(self.downloaded_len())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRecord {
    pub id: String,
    pub protocol: TaskProtocol,
    pub status: TaskStatus,
    pub url: String,
    pub resolved_url: Option<String>,
    pub filename: String,
    pub save_dir: String,
    pub temp_path: Option<String>,
    pub total_bytes: Option<u64>,
    pub downloaded_bytes: u64,
    pub max_connections: u32,
    pub speed_limit_bps: u64,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    #[serde(skip, default)]
    pub headers: HashMap<String, String>,
    pub referer: Option<String>,
    pub resumable: bool,
    pub checksum_sha256: Option<String>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub priority: i32,
    #[serde(default)]
    pub metadata_json: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub completed_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentProgressView {
    pub idx: u32,
    pub start: u64,
    pub current: u64,
    pub end: u64,
    pub state: SegmentState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskView {
    #[serde(flatten)]
    pub record: TaskRecord,
    pub speed_bps: u64,
    pub eta_seconds: Option<u64>,
    pub active_connections: u32,
    #[serde(default)]
    pub live_duration_seconds: Option<f64>,
    #[serde(default)]
    pub bt_stats: Option<BtLiveStats>,
    pub segments: Vec<SegmentProgressView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalSnapshot {
    pub tasks: Vec<TaskView>,
    pub total_download_bps: u64,
    pub speed_history_bps: Vec<u64>,
    pub active_count: usize,
    pub queued_count: usize,
    pub completed_count: usize,
    pub failed_count: usize,
    pub paused_count: usize,
    pub effective_global_limit_bps: u64,
    pub active_schedule_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    pub original_url: String,
    pub final_url: String,
    pub filename: String,
    pub total_bytes: Option<u64>,
    pub resumable: bool,
    pub content_type: Option<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub suggested_dir: String,
    pub matched_category: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTaskRequest {
    pub url: String,
    pub filename: Option<String>,
    pub browser_filename_hint: Option<String>,
    pub save_dir: Option<String>,
    pub max_connections: Option<u32>,
    pub speed_limit_bps: Option<u64>,
    pub headers: Option<HashMap<String, String>>,
    pub referer: Option<String>,
    pub auto_categorize: Option<bool>,
    pub start_immediately: Option<bool>,
    #[serde(default)]
    pub protocol: Option<TaskProtocol>,
    #[serde(default)]
    pub media_options: Option<MediaTaskOptions>,
    #[serde(default)]
    pub bt_options: Option<BtTaskOptions>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchCreateRequest {
    pub urls: Vec<String>,
    pub save_dir: Option<String>,
    pub rename_template: Option<String>,
    pub max_connections: Option<u32>,
    pub speed_limit_bps: Option<u64>,
    pub headers: Option<HashMap<String, String>>,
    pub referer: Option<String>,
    pub auto_categorize: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchPreviewItem {
    pub url: String,
    pub original_name: String,
    pub resolved_name: String,
    pub target_dir: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DirectoryMode {
    Relative,
    Absolute,
}

impl DirectoryMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Relative => "relative",
            Self::Absolute => "absolute",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "absolute" => Self::Absolute,
            _ => Self::Relative,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryRule {
    pub id: String,
    pub name: String,
    pub extensions: Vec<String>,
    pub directory_mode: DirectoryMode,
    pub target_dir: String,
    pub enabled: bool,
    pub sort_order: i32,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProxyMode {
    None,
    #[default]
    System,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyConfig {
    #[serde(default)]
    pub mode: ProxyMode,
    #[serde(default)]
    pub custom_url: String,
    #[serde(default = "default_bypass_list")]
    pub bypass_list: String,
    #[serde(default = "default_true")]
    pub apply_to_downloads: bool,
    #[serde(default)]
    pub apply_to_mirror_probe: bool,
    #[serde(default = "default_true")]
    pub apply_to_updates: bool,
}

fn default_bypass_list() -> String {
    "localhost,127.0.0.1,::1,*.local".to_string()
}

fn default_true() -> bool {
    true
}

impl Default for ProxyConfig {
    fn default() -> Self {
        Self {
            mode: ProxyMode::System,
            custom_url: String::new(),
            bypass_list: default_bypass_list(),
            apply_to_downloads: true,
            apply_to_mirror_probe: false,
            apply_to_updates: true,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloseBehavior {
    #[default]
    Ask,
    MinimizeToTray,
    Exit,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeedSchedule {
    pub id: String,
    pub name: String,
    /// Bitmask: bit 0 = Monday .. bit 6 = Sunday
    pub days_mask: u8,
    /// Minute of day (0..1439)
    pub start_minute: u16,
    /// Minute of day (0..1439). If start_minute > end_minute, wraps past midnight.
    pub end_minute: u16,
    pub download_bps: u64,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubMirrorEntry {
    pub id: String,
    pub name: String,
    pub prefix: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorBenchmarkResult {
    pub id: String,
    pub name: String,
    pub prefix: String,
    pub ok: bool,
    pub latency_ms: Option<u64>,
    pub speed_bps: Option<u64>,
    pub error: Option<String>,
    pub tested_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubMirrorConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub pinned_mirror_id: Option<String>,
    #[serde(default = "default_github_mirrors")]
    pub mirrors: Vec<GithubMirrorEntry>,
}

pub fn default_github_mirrors() -> Vec<GithubMirrorEntry> {
    vec![
        GithubMirrorEntry {
            id: "gh-proxy".to_string(),
            name: "gh-proxy.com".to_string(),
            prefix: "https://gh-proxy.com/".to_string(),
            enabled: true,
        },
        GithubMirrorEntry {
            id: "ghproxy-net".to_string(),
            name: "ghproxy.net".to_string(),
            prefix: "https://ghproxy.net/".to_string(),
            enabled: true,
        },
        GithubMirrorEntry {
            id: "ghfast".to_string(),
            name: "ghfast.top".to_string(),
            prefix: "https://ghfast.top/".to_string(),
            enabled: true,
        },
        GithubMirrorEntry {
            id: "gh-llkk".to_string(),
            name: "gh.llkk.cc".to_string(),
            prefix: "https://gh.llkk.cc/".to_string(),
            enabled: true,
        },
        GithubMirrorEntry {
            id: "mirror-ghproxy".to_string(),
            name: "mirror.ghproxy.com".to_string(),
            prefix: "https://mirror.ghproxy.com/".to_string(),
            enabled: true,
        },
    ]
}

impl Default for GithubMirrorConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            pinned_mirror_id: None,
            mirrors: default_github_mirrors(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DbIntegrityReport {
    pub ok: bool,
    pub messages: Vec<String>,
    pub db_size_bytes: u64,
    pub task_count: usize,
    pub segment_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticExportResult {
    pub zip_path: String,
    pub size_bytes: u64,
    pub included_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_api_port")]
    pub port: u16,
    #[serde(default = "generate_api_token")]
    pub token: String,
    #[serde(default = "default_true")]
    pub extension_confirm_downloads: bool,
    #[serde(default)]
    pub extension_cancel_cooldown: bool,
}

fn default_api_port() -> u16 {
    17890
}

pub fn generate_api_token() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

impl Default for ApiConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            port: default_api_port(),
            token: generate_api_token(),
            extension_confirm_downloads: true,
            extension_cancel_cooldown: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationConfig {
    #[serde(default)]
    pub webhook_enabled: bool,
    #[serde(default)]
    pub webhook_url: String,
    #[serde(default)]
    pub webhook_secret: String,
    #[serde(default = "default_true")]
    pub webhook_on_complete: bool,
    #[serde(default = "default_true")]
    pub webhook_on_fail: bool,
    #[serde(default)]
    pub post_script_enabled: bool,
    #[serde(default)]
    pub post_script_command: String,
}

impl Default for AutomationConfig {
    fn default() -> Self {
        Self {
            webhook_enabled: false,
            webhook_url: String::new(),
            webhook_secret: String::new(),
            webhook_on_complete: true,
            webhook_on_fail: true,
            post_script_enabled: false,
            post_script_command: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionHandoffRequest {
    pub url: String,
    pub filename_hint: Option<String>,
    pub referer: Option<String>,
    pub cookie: Option<String>,
    pub user_agent: Option<String>,
    pub page_url: Option<String>,
    pub file_size: Option<u64>,
    pub mime_type: Option<String>,
    pub force_confirm: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingHandoffPayload {
    pub handoff_id: String,
    pub url: String,
    pub filename_hint: Option<String>,
    pub referer: Option<String>,
    pub page_url: Option<String>,
    pub file_size: Option<u64>,
    pub mime_type: Option<String>,
    pub suggested_dir: String,
    pub default_connections: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandoffResolution {
    pub handoff_id: String,
    /// "accept" | "return_to_browser" | "cancel"
    pub action: String,
    pub filename: Option<String>,
    pub save_dir: Option<String>,
    pub max_connections: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionHandoffResponse {
    /// "accepted" | "returned_to_browser" | "cancelled"
    pub action: String,
    pub task_id: Option<String>,
    pub cooldown_seconds: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiAppearance {
    pub density: String,
    pub font_scale: String,
    pub surface_style: String,
}

fn default_orb_opacity() -> u8 {
    95
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FloatingOrbStyle {
    #[default]
    Bar,
    Circle,
    Taskbar,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskbarSlot {
    #[default]
    Left,
    Right,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FloatingOrbConfig {
    #[serde(default)]
    pub style: FloatingOrbStyle,
    #[serde(default)]
    pub taskbar_slot: TaskbarSlot,
    #[serde(default = "default_true")]
    pub always_on_top: bool,
    #[serde(default = "default_true")]
    pub show_speed: bool,
    #[serde(default = "default_true")]
    pub show_task_count: bool,
    #[serde(default = "default_orb_opacity")]
    pub opacity: u8,
    #[serde(default)]
    pub auto_hide_when_idle: bool,
}

impl Default for FloatingOrbConfig {
    fn default() -> Self {
        Self {
            style: FloatingOrbStyle::Bar,
            taskbar_slot: TaskbarSlot::Left,
            always_on_top: true,
            show_speed: true,
            show_task_count: true,
            opacity: default_orb_opacity(),
            auto_hide_when_idle: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryPreset {
    pub id: String,
    pub name: String,
    pub path: String,
}

fn default_intercepted_browsers() -> Vec<String> {
    vec![
        "chrome".to_string(),
        "edge".to_string(),
        "firefox".to_string(),
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    pub default_download_dir: String,
    pub max_concurrent_tasks: u32,
    pub default_connections: u32,
    pub global_speed_limit_bps: u64,
    pub auto_categorize: bool,
    pub verify_chunk_sha256: bool,
    pub theme: String,
    pub accent_color: String,
    #[serde(default)]
    pub appearance: Option<UiAppearance>,
    pub user_agent: String,
    #[serde(default)]
    pub close_behavior: CloseBehavior,
    #[serde(default = "default_true")]
    pub lightweight_mode: bool,
    #[serde(default = "default_true")]
    pub show_tray_speed: bool,
    #[serde(default)]
    pub toast_progress_enabled: bool,
    #[serde(default = "default_true")]
    pub keep_awake: bool,
    #[serde(default = "default_true")]
    pub clipboard_monitor: bool,
    #[serde(default)]
    pub proxy: ProxyConfig,
    #[serde(default)]
    pub github_mirror: GithubMirrorConfig,
    #[serde(default)]
    pub api: ApiConfig,
    #[serde(default)]
    pub automation: AutomationConfig,
    #[serde(default)]
    pub bt: BtConfig,
    #[serde(default)]
    pub auto_extract: AutoExtractConfig,
    #[serde(default)]
    pub updater: UpdaterConfig,
    #[serde(default)]
    pub floating_orb_enabled: bool,
    #[serde(default)]
    pub floating_orb: FloatingOrbConfig,
    #[serde(default)]
    pub directory_presets: Vec<DirectoryPreset>,
    #[serde(default = "default_true")]
    pub clipboard_auto_open: bool,
    #[serde(default = "default_intercepted_browsers")]
    pub intercepted_browsers: Vec<String>,
    #[serde(default)]
    pub auto_start_silent: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HashAlgorithm {
    Sha256,
    Sha512,
    Sha1,
    Md5,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HashVerifyResult {
    pub algorithm: HashAlgorithm,
    pub digest: String,
    pub expected: Option<String>,
    pub matched: Option<bool>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub portable_mode: bool,
    pub data_dir: String,
    pub db_path: String,
    pub api_bound_port: Option<u16>,
    #[serde(default)]
    pub extension_connected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingFsIntent {
    pub id: String,
    pub task_id: String,
    pub op_type: String,
    pub src_path: String,
    pub dst_path: String,
    pub created_at: i64,
}

// ---------------------------------------------------------------------------
// Phase 4: Credential Vault
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultSecret {
    #[serde(default)]
    pub cookies: Option<String>,
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub extra_headers: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultAccountSummary {
    pub id: String,
    pub site_key: String,
    pub display_name: String,
    pub domain: String,
    pub auth_type: String,
    pub is_primary: bool,
    pub has_cookies: bool,
    pub has_token: bool,
    pub header_count: usize,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveVaultAccountRequest {
    pub id: Option<String>,
    pub site_key: String,
    pub display_name: String,
    pub domain: String,
    #[serde(default = "default_auth_type")]
    pub auth_type: String,
    #[serde(default)]
    pub is_primary: bool,
    pub secret: VaultSecret,
}

fn default_auth_type() -> String {
    "cookie".to_string()
}

#[derive(Debug, Clone)]
pub struct VaultAccountRow {
    pub id: String,
    pub site_key: String,
    pub display_name: String,
    pub domain: String,
    pub auth_type: String,
    pub is_primary: bool,
    pub encrypted_secret_b64: String,
    pub nonce_b64: String,
    pub created_at: i64,
    pub updated_at: i64,
}

// ---------------------------------------------------------------------------
// Phase 4: Sandboxed JS Extension System
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionPermissions {
    #[serde(default)]
    pub hosts: Vec<String>,
    #[serde(default)]
    pub vault: Vec<String>,
    #[serde(default)]
    pub storage: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub entry: String,
    #[serde(default)]
    pub url_patterns: Vec<String>,
    #[serde(default)]
    pub text_patterns: Vec<String>,
    #[serde(default)]
    pub permissions: ExtensionPermissions,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledExtension {
    pub manifest: ExtensionManifest,
    pub install_dir: String,
    pub enabled: bool,
    pub installed_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedItem {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub referer: Option<String>,
    #[serde(default)]
    pub mime_type: Option<String>,
    #[serde(default)]
    pub protocol: Option<TaskProtocol>,
    #[serde(default)]
    pub selected_by_default: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedResource {
    pub source: String,
    pub extension_id: Option<String>,
    pub title: String,
    pub items: Vec<ResolvedItem>,
    #[serde(default)]
    pub media: Option<MediaProbeResult>,
    #[serde(default)]
    pub bt: Option<BtProbeResult>,
    #[serde(default)]
    pub note: Option<String>,
}

// ---------------------------------------------------------------------------
// Phase 4: Native HLS / DASH Media Engine & Managed FFmpeg
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaTrack {
    pub id: String,
    /// "video" | "audio" | "combined"
    pub kind: String,
    pub url: String,
    pub label: String,
    #[serde(default)]
    pub bandwidth: Option<u64>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub codecs: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub frame_rate: Option<String>,
    #[serde(default)]
    pub mime_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaProbeResult {
    pub original_url: String,
    pub final_url: String,
    pub protocol: TaskProtocol,
    pub title: String,
    pub suggested_filename: String,
    pub is_live: bool,
    pub duration_seconds: Option<f64>,
    pub segment_count: Option<usize>,
    pub encrypted: bool,
    pub tracks: Vec<MediaTrack>,
    pub ffmpeg_available: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaTaskOptions {
    #[serde(default)]
    pub video_track_url: Option<String>,
    #[serde(default)]
    pub audio_track_url: Option<String>,
    #[serde(default)]
    pub is_live: bool,
    #[serde(default)]
    pub container: Option<String>,
    #[serde(default)]
    pub selected_label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FfmpegStatus {
    pub available: bool,
    pub source: String,
    pub path: Option<String>,
    pub version: Option<String>,
}

// ---------------------------------------------------------------------------
// Phase 5: BitTorrent Engine, Auto-Extract, Protocol Association & Updater
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BtFileEntry {
    pub index: usize,
    pub path: String,
    pub size: u64,
    #[serde(default = "default_true")]
    pub selected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BtProbeResult {
    /// "magnet" | "torrent"
    pub source_kind: String,
    pub info_hash: String,
    pub name: String,
    pub total_bytes: u64,
    pub files: Vec<BtFileEntry>,
    pub trackers: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BtTaskOptions {
    #[serde(default)]
    pub torrent_bytes_b64: Option<String>,
    #[serde(default)]
    pub selected_files: Vec<usize>,
    #[serde(default)]
    pub trackers: Vec<String>,
    #[serde(default = "default_true")]
    pub stop_seeding_on_complete: bool,
    #[serde(default = "default_seed_ratio")]
    pub max_seed_ratio: f32,
}

fn default_seed_ratio() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BtConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_bt_port")]
    pub listen_port: u16,
    #[serde(default = "default_true")]
    pub enable_dht: bool,
    #[serde(default = "default_true")]
    pub stop_seeding_on_complete: bool,
    #[serde(default = "default_seed_ratio")]
    pub max_seed_ratio: f32,
    #[serde(default = "default_bt_trackers")]
    pub trackers: Vec<String>,
}

fn default_bt_port() -> u16 {
    42068
}

pub fn default_bt_trackers() -> Vec<String> {
    vec![
        "udp://tracker.opentrackr.org:1337/announce".to_string(),
        "udp://open.stealth.si:80/announce".to_string(),
        "udp://tracker.torrent.eu.org:451/announce".to_string(),
        "udp://open.demonii.com:1337/announce".to_string(),
        "udp://exodus.desync.com:6969/announce".to_string(),
    ]
}

impl Default for BtConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            listen_port: default_bt_port(),
            enable_dht: true,
            stop_seeding_on_complete: true,
            max_seed_ratio: default_seed_ratio(),
            trackers: default_bt_trackers(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BtLiveStats {
    pub peers_connected: u32,
    pub peers_seen: u32,
    pub upload_bps: u64,
    pub uploaded_bytes: u64,
    pub seed_ratio: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoExtractConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub create_subfolder: bool,
    #[serde(default)]
    pub delete_archive_to_trash: bool,
}

impl Default for AutoExtractConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            create_subfolder: true,
            delete_archive_to_trash: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractResult {
    pub archive_path: String,
    pub output_dir: String,
    pub files_extracted: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdaterConfig {
    #[serde(default = "default_update_channel")]
    pub channel: String,
    #[serde(default)]
    pub manifest_url: String,
    #[serde(default)]
    pub public_key: String,
    #[serde(default)]
    pub auto_check: bool,
}

fn default_update_channel() -> String {
    "stable".to_string()
}

impl Default for UpdaterConfig {
    fn default() -> Self {
        Self {
            channel: default_update_channel(),
            manifest_url: String::new(),
            public_key: String::new(),
            auto_check: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAsset {
    pub name: String,
    #[serde(alias = "download_url", alias = "browser_download_url")]
    pub url: String,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub minisig: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateManifest {
    pub version: String,
    #[serde(default = "default_update_channel")]
    pub channel: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub download_url: String,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub minisig: Option<String>,
    /// Per-mode assets (installer / portable). When present the updater picks the
    /// asset matching how Veloce is currently running; top-level download_url/sha256
    /// remain the legacy single-asset fallback.
    #[serde(default)]
    pub assets: Vec<UpdateAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub has_update: bool,
    pub channel: String,
    pub notes: String,
    pub download_url: Option<String>,
    pub sha256: Option<String>,
    pub minisig: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressEvent {
    /// "downloading" | "verifying" | "installing"
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtocolAssociationStatus {
    pub supported: bool,
    pub magnet_registered: bool,
    pub veloce_scheme_registered: bool,
    pub torrent_file_registered: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskSpaceInfo {
    pub path: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub used_bytes: u64,
}
