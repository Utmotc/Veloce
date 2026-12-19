use veloce_core::config::AppPaths;
use veloce_core::db::Database;
use veloce_core::ProtocolAssociationStatus;

/// Extract a target passed via `--open <target>`, a `magnet:`/`veloce:` URI, or a `.torrent` path.
pub fn extract_open_arg_from_env() -> Option<String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].trim();
        if arg == "--open" {
            if let Some(next) = args.get(i + 1) {
                let t = next.trim();
                if !t.is_empty() {
                    return Some(t.to_string());
                }
            }
            i += 2;
            continue;
        }
        let lower = arg.to_ascii_lowercase();
        if lower.starts_with("magnet:")
            || lower.starts_with("veloce:")
            || lower.ends_with(".torrent")
        {
            return Some(arg.to_string());
        }
        i += 1;
    }
    None
}

/// If a Veloce desktop instance is already listening on `127.0.0.1`, forward `target` via
/// authenticated `POST /api/v1/open` so we avoid launching a duplicate window.
pub fn try_forward_open_to_running_instance(target: &str) -> bool {
    let Ok(paths) = AppPaths::discover() else {
        return false;
    };
    let Ok(db) = Database::open_read_only(&paths.db_path) else {
        return false;
    };
    let Ok(prefs) = db.load_preferences() else {
        return false;
    };
    if !prefs.api.enabled || prefs.api.token.trim().is_empty() {
        return false;
    }

    let base_port = prefs.api.port;
    let payload = serde_json::json!({ "target": target }).to_string();
    let token = prefs.api.token;

    // Minimal synchronous HTTP/1.1 probe to avoid spinning up a full tokio runtime before exit
    for offset in 0..10u16 {
        let port = base_port.saturating_add(offset);
        let addr = format!("127.0.0.1:{port}");
        let Ok(mut stream) = std::net::TcpStream::connect_timeout(
            &match addr.parse() {
                Ok(a) => a,
                Err(_) => continue,
            },
            std::time::Duration::from_millis(120),
        ) else {
            continue;
        };
        let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(800)));
        let req = format!(
            "POST /api/v1/open HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nX-Veloce-Token: {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
            payload.len()
        );
        use std::io::{Read, Write};
        if stream.write_all(req.as_bytes()).is_err() {
            continue;
        }
        let mut buf = [0u8; 256];
        if let Ok(n) = stream.read(&mut buf) {
            let head = String::from_utf8_lossy(&buf[..n]);
            if head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.1 202") {
                return true;
            }
        }
    }
    false
}

#[cfg(windows)]
pub fn get_protocol_association_status() -> ProtocolAssociationStatus {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let check_cmd = |subkey: &str| -> bool {
        hkcu.open_subkey(subkey)
            .and_then(|k| k.get_value::<String, _>(""))
            .is_ok_and(|v| v.to_ascii_lowercase().contains("veloce"))
    };

    ProtocolAssociationStatus {
        supported: true,
        magnet_registered: check_cmd(r"Software\Classes\magnet\shell\open\command"),
        veloce_scheme_registered: check_cmd(r"Software\Classes\veloce\shell\open\command"),
        torrent_file_registered: hkcu
            .open_subkey(r"Software\Classes\.torrent")
            .and_then(|k| k.get_value::<String, _>(""))
            .is_ok_and(|v| v == "Veloce.Torrent"),
    }
}

#[cfg(not(windows))]
pub fn get_protocol_association_status() -> ProtocolAssociationStatus {
    ProtocolAssociationStatus {
        supported: false,
        magnet_registered: false,
        veloce_scheme_registered: false,
        torrent_file_registered: false,
    }
}

#[cfg(windows)]
pub fn register_protocol_associations() -> Result<ProtocolAssociationStatus, String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let exe = std::env::current_exe().map_err(|e| format!("无法获取当前程序路径: {e}"))?;
    let exe_str = exe.to_string_lossy().to_string();
    let open_cmd = format!("\"{exe_str}\" --open \"%1\"");
    let icon_val = format!("\"{exe_str}\",0");

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);

    // magnet://
    {
        let (k, _) = hkcu
            .create_subkey(r"Software\Classes\magnet")
            .map_err(|e| e.to_string())?;
        k.set_value("", &"URL:Magnet Protocol")
            .map_err(|e| e.to_string())?;
        k.set_value("URL Protocol", &"").map_err(|e| e.to_string())?;
        let (ik, _) = hkcu
            .create_subkey(r"Software\Classes\magnet\DefaultIcon")
            .map_err(|e| e.to_string())?;
        ik.set_value("", &icon_val).map_err(|e| e.to_string())?;
        let (ck, _) = hkcu
            .create_subkey(r"Software\Classes\magnet\shell\open\command")
            .map_err(|e| e.to_string())?;
        ck.set_value("", &open_cmd).map_err(|e| e.to_string())?;
    }

    // veloce://
    {
        let (k, _) = hkcu
            .create_subkey(r"Software\Classes\veloce")
            .map_err(|e| e.to_string())?;
        k.set_value("", &"URL:Veloce Protocol")
            .map_err(|e| e.to_string())?;
        k.set_value("URL Protocol", &"").map_err(|e| e.to_string())?;
        let (ik, _) = hkcu
            .create_subkey(r"Software\Classes\veloce\DefaultIcon")
            .map_err(|e| e.to_string())?;
        ik.set_value("", &icon_val).map_err(|e| e.to_string())?;
        let (ck, _) = hkcu
            .create_subkey(r"Software\Classes\veloce\shell\open\command")
            .map_err(|e| e.to_string())?;
        ck.set_value("", &open_cmd).map_err(|e| e.to_string())?;
    }

    // .torrent -> Veloce.Torrent ProgID
    {
        let (ext_k, _) = hkcu
            .create_subkey(r"Software\Classes\.torrent")
            .map_err(|e| e.to_string())?;
        ext_k
            .set_value("", &"Veloce.Torrent")
            .map_err(|e| e.to_string())?;
        ext_k
            .set_value("Content Type", &"application/x-bittorrent")
            .map_err(|e| e.to_string())?;

        let (prog_k, _) = hkcu
            .create_subkey(r"Software\Classes\Veloce.Torrent")
            .map_err(|e| e.to_string())?;
        prog_k
            .set_value("", &"Veloce BitTorrent Seed")
            .map_err(|e| e.to_string())?;
        let (ik, _) = hkcu
            .create_subkey(r"Software\Classes\Veloce.Torrent\DefaultIcon")
            .map_err(|e| e.to_string())?;
        ik.set_value("", &icon_val).map_err(|e| e.to_string())?;
        let (ck, _) = hkcu
            .create_subkey(r"Software\Classes\Veloce.Torrent\shell\open\command")
            .map_err(|e| e.to_string())?;
        ck.set_value("", &open_cmd).map_err(|e| e.to_string())?;
    }

    Ok(get_protocol_association_status())
}

#[cfg(not(windows))]
pub fn register_protocol_associations() -> Result<ProtocolAssociationStatus, String> {
    Err("当前平台暂不支持一键注册系统协议关联".into())
}

#[cfg(windows)]
pub fn unregister_protocol_associations() -> Result<ProtocolAssociationStatus, String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let _ = hkcu.delete_subkey_all(r"Software\Classes\magnet");
    let _ = hkcu.delete_subkey_all(r"Software\Classes\veloce");
    let _ = hkcu.delete_subkey_all(r"Software\Classes\Veloce.Torrent");
    if let Ok(ext_k) = hkcu.open_subkey_with_flags(
        r"Software\Classes\.torrent",
        winreg::enums::KEY_READ | winreg::enums::KEY_WRITE,
    ) {
        if ext_k
            .get_value::<String, _>("")
            .is_ok_and(|v| v == "Veloce.Torrent")
        {
            let _ = ext_k.delete_value("");
        }
    }
    Ok(get_protocol_association_status())
}

#[cfg(not(windows))]
pub fn unregister_protocol_associations() -> Result<ProtocolAssociationStatus, String> {
    Ok(get_protocol_association_status())
}

/// Detect whether the process was launched in silent tray-only mode (e.g. from Windows startup).
pub fn has_silent_arg_from_env() -> bool {
    std::env::args().skip(1).any(|arg| {
        let lower = arg.trim().to_ascii_lowercase();
        matches!(lower.as_str(), "--silent" | "--autostart" | "--minimized")
    })
}

/// Enable or disable Windows HKCU Run auto-start entry launching Veloce silently into the tray.
#[cfg(windows)]
pub fn sync_auto_start_registry(enabled: bool) -> Result<(), String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let run_key = hkcu
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            KEY_SET_VALUE,
        )
        .map_err(|e| format!("无法访问开机自启注册表项: {e}"))?;

    if enabled {
        let exe = std::env::current_exe().map_err(|e| format!("无法获取当前程序路径: {e}"))?;
        let cmd = format!("\"{}\" --silent", exe.to_string_lossy());
        run_key
            .set_value("Veloce", &cmd)
            .map_err(|e| format!("写入开机自启项失败: {e}"))?;
    } else if let Err(err) = run_key.delete_value("Veloce") {
        if err.kind() != std::io::ErrorKind::NotFound {
            return Err(format!("移除开机自启项失败: {err}"));
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn sync_auto_start_registry(_enabled: bool) -> Result<(), String> {
    Ok(())
}
