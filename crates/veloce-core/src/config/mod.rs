use crate::error::{VeloceError, VeloceResult};
use crate::types::{
    ApiConfig, AutoExtractConfig, AutomationConfig, BtConfig, CloseBehavior, FloatingOrbConfig,
    GithubMirrorConfig, Preferences, ProxyConfig, UpdaterConfig,
};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub logs_dir: PathBuf,
    pub portable_mode: bool,
}

impl AppPaths {
    /// Detect data directory using priority:
    /// 1. `VELOCE_DATA_DIR` environment variable
    /// 2. Portable mode: `portable.flag` or `data/` beside the executable
    /// 3. Standard OS application data directory
    pub fn discover() -> VeloceResult<Self> {
        if let Ok(env_dir) = std::env::var("VELOCE_DATA_DIR") {
            if !env_dir.trim().is_empty() {
                return Self::from_data_dir(PathBuf::from(env_dir), true);
            }
        }

        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(exe_dir) = exe_path.parent() {
                let portable_flag = exe_dir.join("portable.flag");
                let local_data = exe_dir.join("data");
                if portable_flag.exists() || local_data.is_dir() {
                    return Self::from_data_dir(local_data, true);
                }
            }
        }

        let base = dirs::data_dir()
            .or_else(dirs::home_dir)
            .ok_or_else(|| VeloceError::Internal("Unable to determine OS data directory".into()))?;
        Self::from_data_dir(base.join("Veloce"), false)
    }

    pub fn from_data_dir(data_dir: PathBuf, portable_mode: bool) -> VeloceResult<Self> {
        std::fs::create_dir_all(&data_dir)?;
        let logs_dir = data_dir.join("logs");
        std::fs::create_dir_all(&logs_dir)?;
        let db_path = data_dir.join("veloce.db");
        Ok(Self {
            data_dir,
            db_path,
            logs_dir,
            portable_mode,
        })
    }
}

pub fn default_download_dir() -> PathBuf {
    dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Downloads")))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn default_preferences() -> Preferences {
    let dl = default_download_dir();
    Preferences {
        default_download_dir: normalize_display_path(&dl),
        max_concurrent_tasks: 3,
        default_connections: 8,
        global_speed_limit_bps: 0,
        auto_categorize: false,
        verify_chunk_sha256: true,
        theme: "light".to_string(),
        accent_color: "zinc".to_string(),
        appearance: None,
        user_agent: format!("Veloce/{} (Modern Download Manager)", env!("CARGO_PKG_VERSION")),
        close_behavior: CloseBehavior::Ask,
        lightweight_mode: true,
        show_tray_speed: true,
        toast_progress_enabled: false,
        keep_awake: true,
        clipboard_monitor: true,
        proxy: ProxyConfig::default(),
        github_mirror: GithubMirrorConfig::default(),
        api: ApiConfig::default(),
        automation: AutomationConfig::default(),
        bt: BtConfig::default(),
        auto_extract: AutoExtractConfig::default(),
        updater: UpdaterConfig::default(),
        floating_orb_enabled: false,
        floating_orb: FloatingOrbConfig::default(),
        directory_presets: Vec::new(),
        clipboard_auto_open: true,
        intercepted_browsers: vec![
            "chrome".to_string(),
            "edge".to_string(),
            "firefox".to_string(),
        ],
        auto_start_silent: false,
    }
}

pub fn normalize_display_path(path: &Path) -> String {
    let cleaned = dunce::simplified(path);
    cleaned.to_string_lossy().to_string()
}
