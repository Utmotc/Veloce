use crate::error::VeloceResult;
use crate::types::{ProxyConfig, ProxyMode};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyScope {
    Download,
    MirrorProbe,
    Update,
}

fn scope_enabled(cfg: &ProxyConfig, scope: ProxyScope) -> bool {
    match scope {
        ProxyScope::Download => cfg.apply_to_downloads,
        ProxyScope::MirrorProbe => cfg.apply_to_mirror_probe,
        ProxyScope::Update => cfg.apply_to_updates,
    }
}

/// Detect the operating system's active proxy server URL.
pub fn detect_system_proxy() -> Option<String> {
    #[cfg(windows)]
    {
        detect_windows_proxy()
    }
    #[cfg(not(windows))]
    {
        for key in [
            "HTTPS_PROXY",
            "https_proxy",
            "HTTP_PROXY",
            "http_proxy",
            "ALL_PROXY",
            "all_proxy",
        ] {
            if let Ok(val) = std::env::var(key) {
                let trimmed = val.trim();
                if !trimmed.is_empty() {
                    return Some(normalize_proxy_scheme(trimmed, "http"));
                }
            }
        }
        None
    }
}

#[cfg(windows)]
fn detect_windows_proxy() -> Option<String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
        .ok()?;

    // ProxyEnable is written by Clash / v2rayN / Shadowsocks and most other Windows
    // proxy clients when the system proxy is toggled. It is a DWORD, but a few tools
    // write a string; accept both so toggling is detected reliably.
    let enabled = match key.get_value::<u32, _>("ProxyEnable") {
        Ok(v) => v != 0,
        Err(_) => key
            .get_value::<String, _>("ProxyEnable")
            .map(|v| v.trim() != "0" && !v.trim().is_empty())
            .unwrap_or(false),
    };
    if !enabled {
        return None;
    }

    let server: String = key.get_value("ProxyServer").ok()?;
    let trimmed = server.trim();
    if trimmed.is_empty() {
        return None;
    }

    parse_windows_proxy_server(trimmed)
}

pub fn parse_windows_proxy_server(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Simple single-server format: "127.0.0.1:7890" or "http://127.0.0.1:7890"
    if !trimmed.contains('=') {
        return Some(normalize_proxy_scheme(trimmed, "http"));
    }

    // Protocol-keyed format: "http=127.0.0.1:7890;https=127.0.0.1:7890;socks=127.0.0.1:7891"
    let mut https_val: Option<String> = None;
    let mut http_val: Option<String> = None;
    let mut socks_val: Option<String> = None;

    for part in trimmed.split(';') {
        if let Some((proto, addr)) = part.split_once('=') {
            let p = proto.trim().to_ascii_lowercase();
            let a = addr.trim();
            if a.is_empty() {
                continue;
            }
            match p.as_str() {
                "https" => https_val = Some(normalize_proxy_scheme(a, "http")),
                "http" => http_val = Some(normalize_proxy_scheme(a, "http")),
                "socks" | "socks5" => socks_val = Some(normalize_proxy_scheme(a, "socks5")),
                "socks4" => socks_val = Some(normalize_proxy_scheme(a, "socks4")),
                _ => {}
            }
        }
    }

    https_val.or(http_val).or(socks_val)
}

fn normalize_proxy_scheme(addr: &str, default_scheme: &str) -> String {
    if addr.contains("://") {
        addr.to_string()
    } else {
        format!("{default_scheme}://{addr}")
    }
}

/// Resolve the effective proxy URL for a given scope based on user preferences.
pub fn resolve_proxy_url(cfg: &ProxyConfig, scope: ProxyScope) -> Option<String> {
    let detected = detect_system_proxy();
    resolve_proxy_url_with(cfg, scope, detected.as_deref())
}

/// Pure variant of [`resolve_proxy_url`] that takes a previously detected system proxy.
/// Keeping detection outside makes switching behaviour deterministic and testable.
pub fn resolve_proxy_url_with(
    cfg: &ProxyConfig,
    scope: ProxyScope,
    system_proxy: Option<&str>,
) -> Option<String> {
    if !scope_enabled(cfg, scope) {
        return None;
    }

    match cfg.mode {
        ProxyMode::None => None,
        ProxyMode::System => system_proxy
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| normalize_proxy_scheme(s, "http")),
        ProxyMode::Custom => {
            let trimmed = cfg.custom_url.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(normalize_proxy_scheme(trimmed, "http"))
            }
        }
    }
}

fn normalized_bypass_list(raw: &str) -> String {
    raw.replace(';', ",")
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join(",")
}

fn client_fingerprint(
    cfg: &ProxyConfig,
    scope: ProxyScope,
    resolved_proxy: Option<&str>,
) -> String {
    format!(
        "scope={scope:?};enabled={};mode={:?};proxy={};bypass={}",
        scope_enabled(cfg, scope),
        cfg.mode,
        resolved_proxy.unwrap_or(""),
        normalized_bypass_list(&cfg.bypass_list),
    )
}

/// Build a `reqwest::Client` from an already resolved proxy URL (or direct when `None`).
fn build_http_client_for_proxy(
    cfg: &ProxyConfig,
    proxy_url: Option<&str>,
) -> VeloceResult<reqwest::Client> {
    let mut builder = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .pool_max_idle_per_host(32)
        .tcp_keepalive(Duration::from_secs(30));

    if let Some(proxy_url) = proxy_url {
        match reqwest::Proxy::all(proxy_url) {
            Ok(mut proxy) => {
                let bypass = cfg.bypass_list.trim();
                if !bypass.is_empty() {
                    let normalized = bypass.replace(';', ",");
                    proxy = proxy.no_proxy(reqwest::NoProxy::from_string(&normalized));
                }
                builder = builder.proxy(proxy);
            }
            Err(err) => {
                tracing::warn!(error = %err, "Invalid proxy URL; falling back to direct connection");
                builder = builder.no_proxy();
            }
        }
    } else {
        builder = builder.no_proxy();
    }

    Ok(builder.build()?)
}

/// Build a `reqwest::Client` configured with the resolved scoped proxy and bypass list.
pub fn build_http_client(cfg: &ProxyConfig, scope: ProxyScope) -> VeloceResult<reqwest::Client> {
    let resolved = resolve_proxy_url(cfg, scope);
    build_http_client_for_proxy(cfg, resolved.as_deref())
}

struct CachedClient {
    fingerprint: String,
    client: reqwest::Client,
}

type SystemProxyDetector = Arc<dyn Fn() -> Option<String> + Send + Sync>;

/// A cloneable, proxy-aware HTTP client handle.
///
/// Unlike a plain `reqwest::Client` whose proxy is frozen at construction time, this
/// handle re-evaluates the configured scope (including the Windows system proxy
/// registry toggle) before every request. When the effective proxy changes it builds
/// a fresh client with a fresh connection pool, so closing the proxy software takes
/// effect on the next request/retry without restarting Veloce or re-saving settings.
#[derive(Clone)]
pub struct ProxyClient {
    scope: ProxyScope,
    config: Arc<RwLock<ProxyConfig>>,
    cache: Arc<RwLock<CachedClient>>,
    detector: SystemProxyDetector,
}

impl ProxyClient {
    pub fn new(cfg: ProxyConfig, scope: ProxyScope) -> VeloceResult<Self> {
        Self::with_detector(cfg, scope, detect_system_proxy)
    }

    pub fn with_detector<F>(cfg: ProxyConfig, scope: ProxyScope, detector: F) -> VeloceResult<Self>
    where
        F: Fn() -> Option<String> + Send + Sync + 'static,
    {
        let detector: SystemProxyDetector = Arc::new(detector);
        let detected = detector();
        let resolved = resolve_proxy_url_with(&cfg, scope, detected.as_deref());
        let fingerprint = client_fingerprint(&cfg, scope, resolved.as_deref());
        let client = build_http_client_for_proxy(&cfg, resolved.as_deref())?;
        Ok(Self {
            scope,
            config: Arc::new(RwLock::new(cfg)),
            cache: Arc::new(RwLock::new(CachedClient {
                fingerprint,
                client,
            })),
            detector,
        })
    }

    /// Replace the proxy preferences (called when settings are saved).
    pub fn update_config(&self, cfg: ProxyConfig) {
        match self.config.write() {
            Ok(mut guard) => *guard = cfg,
            Err(poisoned) => *poisoned.into_inner() = cfg,
        }
    }

    fn current_config(&self) -> ProxyConfig {
        match self.config.read() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// Effective proxy for the next request, or `None` when connecting directly.
    pub fn resolved_proxy(&self) -> Option<String> {
        let cfg = self.current_config();
        let detected = (self.detector)();
        resolve_proxy_url_with(&cfg, self.scope, detected.as_deref())
    }

    /// Return a client matching the current system proxy state, rebuilding only on change.
    pub fn current(&self) -> reqwest::Client {
        let cfg = self.current_config();
        let detected = (self.detector)();
        let resolved = resolve_proxy_url_with(&cfg, self.scope, detected.as_deref());
        let fingerprint = client_fingerprint(&cfg, self.scope, resolved.as_deref());

        if let Ok(cache) = self.cache.read() {
            if cache.fingerprint == fingerprint {
                return cache.client.clone();
            }
        }

        match build_http_client_for_proxy(&cfg, resolved.as_deref()) {
            Ok(client) => {
                if let Ok(mut cache) = self.cache.write() {
                    *cache = CachedClient {
                        fingerprint,
                        client: client.clone(),
                    };
                }
                client
            }
            Err(err) => {
                tracing::warn!(error = %err, "Failed to rebuild HTTP client; keeping previous client");
                self.cache
                    .read()
                    .map(|cache| cache.client.clone())
                    .unwrap_or_default()
            }
        }
    }

    /// Start a GET request using the current proxy state.
    pub fn get(&self, url: &str) -> reqwest::RequestBuilder {
        self.current().get(url)
    }
}

/// Mask any username/password embedded in a proxy URL before logging or exporting diagnostics.
pub fn sanitize_proxy_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Ok(mut parsed) = Url::parse(trimmed) {
        if !parsed.username().is_empty() || parsed.password().is_some() {
            let _ = parsed.set_username("***");
            let _ = parsed.set_password(Some("***"));
            return parsed.to_string();
        }
        return parsed.to_string();
    }
    // Fallback heuristic for scheme-less strings containing '@'
    if let Some((_, host)) = trimmed.rsplit_once('@') {
        return format!("***@{host}");
    }
    trimmed.to_string()
}
