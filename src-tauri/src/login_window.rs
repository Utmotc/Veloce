use std::path::PathBuf;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use url::Url;
use veloce_core::{SaveVaultAccountRequest, VaultAccountSummary, VaultSecret, VeloceEngine};

pub const LOGIN_WINDOW_LABEL: &str = "veloce-login";

fn login_temp_root(engine: &VeloceEngine) -> PathBuf {
    engine.paths().data_dir.join("tmp-login-webview")
}

pub fn open_login_window(
    app: &AppHandle,
    engine: &VeloceEngine,
    target_url: &str,
    title: Option<&str>,
) -> Result<(), String> {
    let parsed = Url::parse(target_url.trim()).map_err(|e| format!("无效的登录 URL: {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("登录窗口仅支持 HTTP / HTTPS 地址".to_string());
    }

    // Destroy any stale login window first
    if let Some(existing) = app.get_webview_window(LOGIN_WINDOW_LABEL) {
        let _ = existing.destroy();
    }

    let root = login_temp_root(engine);
    let _ = std::fs::remove_dir_all(&root);
    let profile_dir = root.join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir_all(&profile_dir).map_err(|e| e.to_string())?;

    let win_title = title
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Veloce 隔离登录窗口");

    WebviewWindowBuilder::new(app, LOGIN_WINDOW_LABEL, WebviewUrl::External(parsed))
        .title(win_title)
        .incognito(true)
        .data_directory(profile_dir)
        .inner_size(980.0, 720.0)
        .center()
        .build()
        .map_err(|e| format!("创建隔离登录窗口失败: {e}"))?;

    Ok(())
}

pub fn capture_login_cookies(
    app: &AppHandle,
    engine: &VeloceEngine,
    site_key: &str,
    display_name: &str,
    target_url: &str,
    is_primary: bool,
) -> Result<VaultAccountSummary, String> {
    let win = app
        .get_webview_window(LOGIN_WINDOW_LABEL)
        .ok_or_else(|| "请先打开隔离登录窗口并完成登录".to_string())?;
    let parsed = Url::parse(target_url.trim()).map_err(|e| format!("无效的站点 URL: {e}"))?;
    let host = parsed
        .host_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let root_domain = extract_root_domain(&host);

    let mut cookies = win
        .cookies_for_url(parsed.clone())
        .map_err(|e| format!("读取站点 Cookie 失败: {e}"))?;

    if cookies.is_empty() {
        if let Ok(all) = win.cookies() {
            cookies = all
                .into_iter()
                .filter(|c| {
                    let dom = c.domain().unwrap_or_default().trim_start_matches('.').to_ascii_lowercase();
                    !root_domain.is_empty() && (dom == root_domain || dom.ends_with(&format!(".{root_domain}")))
                })
                .collect();
        }
    }

    if cookies.is_empty() {
        return Err("未在隔离窗口中检测到该站点的有效 Cookie，请先完成登录再捕获".to_string());
    }

    let cookie_header = cookies
        .iter()
        .map(|c| format!("{}={}", c.name(), c.value()))
        .collect::<Vec<_>>()
        .join("; ");

    let summary = engine
        .save_vault_account(SaveVaultAccountRequest {
            id: None,
            site_key: site_key.to_string(),
            display_name: display_name.to_string(),
            domain: root_domain,
            auth_type: "cookie".to_string(),
            is_primary,
            secret: VaultSecret {
                cookies: Some(cookie_header),
                token: None,
                extra_headers: std::collections::HashMap::new(),
            },
        })
        .map_err(|e| e.to_string())?;

    let _ = close_login_window(app, engine);
    Ok(summary)
}

pub fn close_login_window(app: &AppHandle, engine: &VeloceEngine) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(LOGIN_WINDOW_LABEL) {
        let _ = win.destroy();
    }
    let root = login_temp_root(engine);
    if root.exists() {
        let _ = std::fs::remove_dir_all(&root);
    }
    Ok(())
}

fn extract_root_domain(host: &str) -> String {
    let parts: Vec<&str> = host.split('.').filter(|s| !s.is_empty()).collect();
    if parts.len() <= 2 {
        return host.to_string();
    }
    parts[parts.len() - 2..].join(".")
}
