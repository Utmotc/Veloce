use veloce_core::config::AppPaths;
use veloce_core::db::Database;
use veloce_core::ProtocolAssociationStatus;
#[cfg(windows)]
use std::path::Path;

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

/// Dedicated Run value used for Veloce's silent tray auto-start.
///
/// Tauri's stock NSIS uninstaller removes a Run value named after the product
/// (`Veloce`). Using a dedicated value prevents install/update/uninstall logic
/// from deleting our entry by accident; our NSIS hook cleans it on real uninstall.
#[cfg(windows)]
pub const AUTOSTART_VALUE_NAME: &str = "VeloceAutoStart";
#[cfg(windows)]
const LEGACY_AUTOSTART_VALUE_NAME: &str = "Veloce";
#[cfg(windows)]
const AUTOSTART_RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const AUTOSTART_APPROVED_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

#[cfg(windows)]
fn autostart_command(exe: &Path) -> String {
    format!("\"{}\" --silent", exe.to_string_lossy())
}

#[cfg(windows)]
fn delete_registry_value_if_exists(key: &winreg::RegKey, name: &str) -> Result<(), String> {
    match key.delete_value(name) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("移除开机自启项失败: {err}")),
    }
}

#[cfg(windows)]
fn registry_value_belongs_to_veloce(key: &winreg::RegKey, name: &str) -> bool {
    key.get_value::<String, _>(name)
        .map(|value| value.to_ascii_lowercase().contains("veloce"))
        .unwrap_or(false)
}

/// Apply the desired auto-start state to a Run key pair. Extracted from the Win32
/// entry points so the write/remove/migration logic can be tested against a
/// temporary HKCU test key without touching the user's real startup entries.
#[cfg(windows)]
fn sync_auto_start_entries(
    run_key: &winreg::RegKey,
    approved_key: Option<&winreg::RegKey>,
    command: &str,
    enabled: bool,
) -> Result<(), String> {
    if enabled {
        run_key
            .set_value(AUTOSTART_VALUE_NAME, &command)
            .map_err(|e| format!("写入开机自启项失败: {e}"))?;
        let stored: String = run_key
            .get_value(AUTOSTART_VALUE_NAME)
            .map_err(|e| format!("校验开机自启项失败: {e}"))?;
        if stored != command {
            return Err("写入开机自启项后校验失败，注册表内容与当前程序路径不一致".into());
        }

        // Migrate entries created by versions before 0.10.1 (which used "Veloce").
        if registry_value_belongs_to_veloce(run_key, LEGACY_AUTOSTART_VALUE_NAME) {
            delete_registry_value_if_exists(run_key, LEGACY_AUTOSTART_VALUE_NAME)?;
        }
        if let Some(approved) = approved_key {
            // A value here with the disabled marker makes Windows skip the Run entry
            // even though it exists. Clearing it restores the user's intent to launch.
            delete_registry_value_if_exists(approved, AUTOSTART_VALUE_NAME)?;
            delete_registry_value_if_exists(approved, LEGACY_AUTOSTART_VALUE_NAME)?;
        }
    } else {
        delete_registry_value_if_exists(run_key, AUTOSTART_VALUE_NAME)?;
        if registry_value_belongs_to_veloce(run_key, LEGACY_AUTOSTART_VALUE_NAME) {
            delete_registry_value_if_exists(run_key, LEGACY_AUTOSTART_VALUE_NAME)?;
        }
        if let Some(approved) = approved_key {
            delete_registry_value_if_exists(approved, AUTOSTART_VALUE_NAME)?;
            delete_registry_value_if_exists(approved, LEGACY_AUTOSTART_VALUE_NAME)?;
        }
    }
    Ok(())
}

/// Enable or disable Windows HKCU Run auto-start entry launching Veloce silently into the tray.
#[cfg(windows)]
pub fn sync_auto_start_registry(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("无法获取当前程序路径: {e}"))?;
    sync_auto_start_for_exe(&exe, enabled)
}

#[cfg(windows)]
fn sync_auto_start_for_exe(exe: &Path, enabled: bool) -> Result<(), String> {
    use std::io::ErrorKind;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE};
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let run_key = match hkcu.open_subkey_with_flags(
        AUTOSTART_RUN_SUBKEY,
        KEY_QUERY_VALUE | KEY_SET_VALUE,
    ) {
        Ok(key) => key,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            let (key, _) = hkcu
                .create_subkey(AUTOSTART_RUN_SUBKEY)
                .map_err(|e| format!("创建开机自启注册表项失败: {e}"))?;
            key
        }
        Err(err) => return Err(format!("无法访问开机自启注册表项: {err}")),
    };
    let approved_key = hkcu
        .open_subkey_with_flags(
            AUTOSTART_APPROVED_SUBKEY,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
        )
        .ok();

    sync_auto_start_entries(
        &run_key,
        approved_key.as_ref(),
        &autostart_command(exe),
        enabled,
    )
}

#[cfg(not(windows))]
pub fn sync_auto_start_registry(_enabled: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(all(test, windows))]
#[allow(clippy::expect_used)]
mod autostart_tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};
    use winreg::enums::{HKEY_CURRENT_USER, REG_BINARY};
    use winreg::{RegKey, RegValue};

    fn disabled_marker() -> RegValue {
        RegValue {
            bytes: vec![3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            vtype: REG_BINARY,
        }
    }

    #[test]
    fn autostart_command_quotes_the_executable_and_requests_silent_tray_mode() {
        let exe = Path::new(r"C:\Program Files\Veloce\veloce-desktop.exe");
        assert_eq!(
            autostart_command(exe),
            "\"C:\\Program Files\\Veloce\\veloce-desktop.exe\" --silent"
        );
    }

    #[test]
    fn autostart_entry_is_written_migrated_and_removable() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root_path = format!(
            r"Software\VeloceAutostartTests-{}-{}",
            std::process::id(),
            nanos
        );
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (run_key, _) = hkcu
            .create_subkey(format!(r"{root_path}\Run"))
            .expect("create test run key");
        let (approved_key, _) = hkcu
            .create_subkey(format!(r"{root_path}\Approved"))
            .expect("create test startup-approved key");

        let command = "\"D:\\SoftWare\\Veloce\\veloce-desktop.exe\" --silent";
        let legacy = "\"C:\\Old\\Veloce\\veloce-desktop.exe\" --silent";
        run_key
            .set_value(LEGACY_AUTOSTART_VALUE_NAME, &legacy)
            .expect("seed legacy entry");
        run_key
            .set_value("UnrelatedStartupApp", &"\"C:\\Other\\app.exe\"")
            .expect("seed unrelated entry");
        approved_key
            .set_raw_value(AUTOSTART_VALUE_NAME, &disabled_marker())
            .expect("seed disabled marker");
        approved_key
            .set_raw_value(LEGACY_AUTOSTART_VALUE_NAME, &disabled_marker())
            .expect("seed legacy disabled marker");

        sync_auto_start_entries(&run_key, Some(&approved_key), command, true)
            .expect("enable autostart");
        assert_eq!(
            run_key
                .get_value::<String, _>(AUTOSTART_VALUE_NAME)
                .expect("new value"),
            command
        );
        assert!(run_key.get_value::<String, _>(LEGACY_AUTOSTART_VALUE_NAME).is_err());
        assert_eq!(
            run_key
                .get_value::<String, _>("UnrelatedStartupApp")
                .expect("unrelated entry must be preserved"),
            "\"C:\\Other\\app.exe\""
        );
        assert!(approved_key.get_raw_value(AUTOSTART_VALUE_NAME).is_err());
        assert!(approved_key.get_raw_value(LEGACY_AUTOSTART_VALUE_NAME).is_err());

        sync_auto_start_entries(&run_key, Some(&approved_key), command, false)
            .expect("disable autostart");
        assert!(run_key.get_value::<String, _>(AUTOSTART_VALUE_NAME).is_err());
        assert!(run_key.get_value::<String, _>("UnrelatedStartupApp").is_ok());
        // Disabling again must be idempotent.
        sync_auto_start_entries(&run_key, Some(&approved_key), command, false)
            .expect("disable autostart again");

        let _ = hkcu.delete_subkey_all(&root_path);
    }
}
