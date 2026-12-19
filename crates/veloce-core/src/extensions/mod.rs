pub mod runtime;

use crate::db::Database;
use crate::error::{VeloceError, VeloceResult};
use crate::extensions::runtime::{run_extension_resolve, ResolveContextPayload};
use crate::types::{ExtensionManifest, InstalledExtension, ResolvedResource};
use crate::vault::CredentialVault;
use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tracing::info;

pub struct ExtensionManager {
    db: Arc<Database>,
    vault: Arc<CredentialVault>,
    extensions_dir: PathBuf,
}

impl ExtensionManager {
    pub fn new(db: Arc<Database>, vault: Arc<CredentialVault>, data_dir: &Path) -> VeloceResult<Self> {
        let extensions_dir = data_dir.join("extensions");
        std::fs::create_dir_all(&extensions_dir)?;
        Ok(Self {
            db,
            vault,
            extensions_dir,
        })
    }

    pub fn list_extensions(&self) -> VeloceResult<Vec<InstalledExtension>> {
        self.db.list_extensions()
    }

    pub fn set_enabled(&self, id: &str, enabled: bool) -> VeloceResult<()> {
        self.db.set_extension_enabled(id, enabled)
    }

    pub fn uninstall(&self, id: &str) -> VeloceResult<()> {
        if let Some(ext) = self.db.get_extension(id)? {
            let p = Path::new(&ext.install_dir);
            if p.starts_with(&self.extensions_dir) && p.exists() {
                let _ = std::fs::remove_dir_all(p);
            }
        }
        self.db.delete_extension(id)
    }

    pub fn install_from_dir(&self, source_dir: &Path) -> VeloceResult<InstalledExtension> {
        let manifest_path = source_dir.join("manifest.json");
        if !manifest_path.is_file() {
            return Err(VeloceError::InvalidInput("扩展目录缺少 manifest.json".into()));
        }
        let raw_manifest = std::fs::read_to_string(&manifest_path)?;
        let mut manifest: ExtensionManifest = serde_json::from_str(&raw_manifest)
            .map_err(|e| VeloceError::InvalidInput(format!("manifest.json 解析失败: {e}")))?;

        let id = manifest.id.trim().to_string();
        if id.is_empty()
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        {
            return Err(VeloceError::InvalidInput(
                "扩展 id 只能包含字母、数字、点、横线和下划线".into(),
            ));
        }
        if manifest.name.trim().is_empty() {
            manifest.name = id.clone();
        }
        if manifest.entry.trim().is_empty() {
            manifest.entry = "index.js".to_string();
        }
        let entry_path = source_dir.join(&manifest.entry);
        if !entry_path.is_file() {
            return Err(VeloceError::InvalidInput(format!(
                "扩展目录缺少入口脚本 '{}'",
                manifest.entry
            )));
        }

        let dest_dir = self.extensions_dir.join(&id);
        if dest_dir.exists() {
            std::fs::remove_dir_all(&dest_dir)?;
        }
        copy_dir_recursive(source_dir, &dest_dir)?;

        let now = chrono::Utc::now().timestamp_millis();
        let installed_at = self
            .db
            .get_extension(&id)?
            .map_or(now, |e| e.installed_at);
        let ext = InstalledExtension {
            manifest,
            install_dir: dest_dir.to_string_lossy().to_string(),
            enabled: true,
            installed_at,
            updated_at: now,
        };
        self.db.upsert_extension(&ext)?;
        info!(extension_id = %ext.manifest.id, "Installed JS extension");
        Ok(ext)
    }

    pub fn match_input(&self, raw_input: &str) -> VeloceResult<Option<(InstalledExtension, ResolveContextPayload)>> {
        let trimmed = raw_input.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let extracted_url = extract_first_url(trimmed);
        let extraction_code = extract_share_code(trimmed);

        let exts = self.db.list_extensions()?;
        for ext in exts {
            if !ext.enabled {
                continue;
            }
            let url_matched = extracted_url.as_deref().is_some_and(|u| {
                ext.manifest
                    .url_patterns
                    .iter()
                    .any(|p| pattern_matches(p, u))
            });
            let text_matched = ext
                .manifest
                .text_patterns
                .iter()
                .any(|p| pattern_matches(p, trimmed));

            if url_matched || text_matched {
                return Ok(Some((
                    ext,
                    ResolveContextPayload {
                        raw_input: trimmed.to_string(),
                        url: extracted_url,
                        extraction_code,
                    },
                )));
            }
        }
        Ok(None)
    }

    pub async fn resolve_with_extension(
        &self,
        ext: &InstalledExtension,
        payload: ResolveContextPayload,
        client: reqwest::Client,
    ) -> VeloceResult<ResolvedResource> {
        let entry = if ext.manifest.entry.trim().is_empty() {
            "index.js"
        } else {
            ext.manifest.entry.as_str()
        };
        let script_path = Path::new(&ext.install_dir).join(entry);
        let script_source = std::fs::read_to_string(&script_path)?;
        run_extension_resolve(
            ext.manifest.clone(),
            script_source,
            payload,
            client,
            Arc::clone(&self.db),
            Arc::clone(&self.vault),
        )
        .await
    }
}

pub fn extract_first_url(input: &str) -> Option<String> {
    let re = Regex::new(r#"https?://[^\s"'<>\]）]+"#).ok()?;
    re.find(input).map(|m| m.as_str().trim_end_matches([',', '.', ';', '，', '。']).to_string())
}

pub fn extract_share_code(input: &str) -> Option<String> {
    let re_zh = Regex::new(r#"(?:提取码|访问码|密码)\s*[:：=]?\s*([A-Za-z0-9]{4,8})\b"#).ok()?;
    if let Some(code) = re_zh
        .captures(input)
        .and_then(|c| c.get(1).map(|m| m.as_str().to_string()))
    {
        return Some(code);
    }
    let re_en = Regex::new(r#"(?i)\b(?:pwd|code)\s*[:：=]\s*([A-Za-z0-9]{4,8})\b"#).ok()?;
    re_en
        .captures(input)
        .and_then(|c| c.get(1).map(|m| m.as_str().to_string()))
}

fn pattern_matches(pattern: &str, candidate: &str) -> bool {
    let p = pattern.trim();
    if p.is_empty() {
        return false;
    }
    if let Some(regex_body) = p.strip_prefix("re:") {
        return Regex::new(regex_body)
            .ok()
            .is_some_and(|re| re.is_match(candidate));
    }
    // Simple glob matching: '*' matches any substring (case-insensitive)
    let mut regex_pat = String::from("(?i)");
    for ch in p.chars() {
        if ch == '*' {
            regex_pat.push_str(".*");
        } else {
            regex_pat.push_str(&regex::escape(&ch.to_string()));
        }
    }
    Regex::new(&regex_pat)
        .ok()
        .is_some_and(|re| re.is_match(candidate))
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> VeloceResult<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            copy_dir_recursive(&path, &target)?;
        } else {
            std::fs::copy(&path, &target)?;
        }
    }
    Ok(())
}
