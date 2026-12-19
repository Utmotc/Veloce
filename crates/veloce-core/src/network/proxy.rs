use crate::error::VeloceResult;
use crate::types::{ProxyConfig, ProxyMode};
use std::time::Duration;
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyScope {
    Download,
    MirrorProbe,
    Update,
}

/// Detect the operating system's active proxy server URL.
pub fn detect_system_proxy() -> Option<String> {
    #[cfg(windows)]
    {
        detect_windows_proxy()
    }
    #[cfg(not(windows))]
    {
        for key in ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"] {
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

    let enabled: u32 = key.get_value("ProxyEnable").unwrap_or(0);
    if enabled == 0 {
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
    let scoped_enabled = match scope {
        ProxyScope::Download => cfg.apply_to_downloads,
        ProxyScope::MirrorProbe => cfg.apply_to_mirror_probe,
        ProxyScope::Update => cfg.apply_to_updates,
    };
    if !scoped_enabled {
        return None;
    }

    match cfg.mode {
        ProxyMode::None => None,
        ProxyMode::System => detect_system_proxy(),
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

/// Build a `reqwest::Client` configured with the resolved scoped proxy and bypass list.
pub fn build_http_client(cfg: &ProxyConfig, scope: ProxyScope) -> VeloceResult<reqwest::Client> {
    let mut builder = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .pool_max_idle_per_host(32)
        .tcp_keepalive(Duration::from_secs(30));

    if let Some(proxy_url) = resolve_proxy_url(cfg, scope) {
        match reqwest::Proxy::all(&proxy_url) {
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
