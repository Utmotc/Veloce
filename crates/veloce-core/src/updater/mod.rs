use crate::error::{VeloceError, VeloceResult};
use crate::network::mirror::candidate_urls_for_download;
use crate::types::{
    GithubMirrorConfig, MirrorBenchmarkResult, UpdateCheckResult, UpdateManifest,
    UpdateProgressEvent, UpdaterConfig,
};
use futures_util::StreamExt;
use minisign_verify::{PublicKey, Signature};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

pub const DEFAULT_GITHUB_RELEASES_URL: &str =
    "https://api.github.com/repos/Utmotc/Veloce/releases";

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedVersion {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Option<String>,
}

fn parse_version(raw: &str) -> Option<ParsedVersion> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let (core, pre) = match trimmed.split_once('-') {
        Some((c, p)) => (c, Some(p.to_ascii_lowercase())),
        None => (trimmed, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some(ParsedVersion {
        major,
        minor,
        patch,
        pre,
    })
}

/// Compare semantic versions including optional pre-release tags (`-beta.1`, `-rc.2`).
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    let (Some(cur), Some(cand)) = (parse_version(current), parse_version(candidate)) else {
        return false;
    };
    let cur_core = (cur.major, cur.minor, cur.patch);
    let cand_core = (cand.major, cand.minor, cand.patch);
    if cand_core != cur_core {
        return cand_core > cur_core;
    }
    match (cur.pre.as_deref(), cand.pre.as_deref()) {
        (Some(_), None) => true,
        (None, Some(_)) => false,
        (Some(a), Some(b)) => compare_prerelease(a, b) == std::cmp::Ordering::Less,
        (None, None) => false,
    }
}

fn compare_prerelease(a: &str, b: &str) -> std::cmp::Ordering {
    let pa: Vec<&str> = a.split('.').collect();
    let pb: Vec<&str> = b.split('.').collect();
    for (xa, xb) in pa.iter().zip(pb.iter()) {
        match (xa.parse::<u64>(), xb.parse::<u64>()) {
            (Ok(na), Ok(nb)) if na != nb => return na.cmp(&nb),
            _ if xa != xb => return xa.cmp(xb),
            _ => {}
        }
    }
    pa.len().cmp(&pb.len())
}

/// Verify detached Minisign signature against downloaded update payload bytes.
pub fn verify_minisign_signature(
    pubkey_str: &str,
    signature_str: &str,
    data: &[u8],
) -> VeloceResult<()> {
    let pk = PublicKey::decode(pubkey_str.trim())
        .map_err(|e| VeloceError::IntegrityFailed(format!("Minisign 公钥格式无效: {e}")))?;
    let sig = Signature::decode(signature_str.trim())
        .map_err(|e| VeloceError::IntegrityFailed(format!("Minisign 签名格式无效: {e}")))?;
    pk.verify(data, &sig, false)
        .map_err(|e| VeloceError::IntegrityFailed(format!("Minisign 签名校验未通过: {e}")))?;
    Ok(())
}

#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    body: String,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

/// Extract the SHA-256 hex digest for `asset_name` from a `SHA256SUMS.txt` body.
pub fn parse_sha256sums_for(text: &str, asset_name: &str) -> Option<String> {
    let target = asset_name.trim().trim_start_matches('*');
    for line in text.trim_start_matches('\u{feff}').lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(2, |c: char| c.is_whitespace());
        let digest = parts.next()?.trim();
        let file = parts.next()?.trim().trim_start_matches('*');
        if digest.len() == 64
            && digest.bytes().all(|b| b.is_ascii_hexdigit())
            && file.eq_ignore_ascii_case(target)
        {
            return Some(digest.to_ascii_lowercase());
        }
    }
    None
}

/// Check for updates from either a custom Veloce manifest JSON or a GitHub Releases API endpoint.
pub async fn check_for_updates(
    client: &reqwest::Client,
    current_version: &str,
    cfg: &UpdaterConfig,
) -> VeloceResult<UpdateCheckResult> {
    check_for_updates_for_mode(client, current_version, cfg, false).await
}

/// Check for updates choosing the best asset for installed (`-setup.exe`) or portable (`-portable.zip`) mode.
pub async fn check_for_updates_for_mode(
    client: &reqwest::Client,
    current_version: &str,
    cfg: &UpdaterConfig,
    prefer_portable: bool,
) -> VeloceResult<UpdateCheckResult> {
    let channel = if cfg.channel.eq_ignore_ascii_case("beta") {
        "beta".to_string()
    } else {
        "stable".to_string()
    };

    let url = if cfg.manifest_url.trim().is_empty() {
        DEFAULT_GITHUB_RELEASES_URL
    } else {
        cfg.manifest_url.trim()
    };
    let resp = client
        .get(url)
        .header("User-Agent", format!("Veloce/{current_version}"))
        .header("Accept", "application/vnd.github+json, application/json")
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(VeloceError::HttpStatus {
            status: resp.status().as_u16(),
            message: format!("请求更新源失败 ({url})"),
        });
    }
    let body = resp.text().await?;

    if let Ok(manifest) = serde_json::from_str::<UpdateManifest>(&body) {
        if channel == "stable" && manifest.channel.eq_ignore_ascii_case("beta") {
            return Ok(UpdateCheckResult {
                current_version: current_version.to_string(),
                latest_version: Some(manifest.version),
                has_update: false,
                channel,
                notes: "当前稳定通道忽略 beta 测试版本".to_string(),
                download_url: None,
                sha256: None,
                minisig: None,
            });
        }
        let has_update = is_newer_version(current_version, &manifest.version);
        return Ok(UpdateCheckResult {
            current_version: current_version.to_string(),
            latest_version: Some(manifest.version),
            has_update,
            channel,
            notes: manifest.notes,
            download_url: Some(manifest.download_url),
            sha256: manifest.sha256,
            minisig: manifest.minisig,
        });
    }

    // Fallback: GitHub Releases API (single object or array of releases)
    let releases: Vec<GithubRelease> = if let Ok(list) = serde_json::from_str(&body) {
        list
    } else {
        vec![serde_json::from_str(&body)
            .map_err(|e| VeloceError::InvalidInput(format!("无法解析更新清单 JSON: {e}")))?]
    };

    let selected = releases
        .into_iter()
        .find(|r| !r.draft && (channel == "beta" || !r.prerelease));

    let Some(rel) = selected else {
        return Ok(UpdateCheckResult {
            current_version: current_version.to_string(),
            latest_version: Some(current_version.to_string()),
            has_update: false,
            channel,
            notes: "暂无已发布的远端版本".to_string(),
            download_url: None,
            sha256: None,
            minisig: None,
        });
    };

    let picked_asset = if prefer_portable {
        rel.assets
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with("-portable.zip"))
            .or_else(|| {
                rel.assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with(".zip"))
            })
            .or_else(|| {
                rel.assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with("-setup.exe"))
            })
            .or_else(|| {
                rel.assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
            })
            .or_else(|| {
                rel.assets
                    .iter()
                    .find(|a| !a.name.eq_ignore_ascii_case("sha256sums.txt"))
            })
    } else {
        rel.assets
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with("-setup.exe"))
            .or_else(|| {
                rel.assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
            })
            .or_else(|| {
                rel.assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with("-portable.zip"))
            })
            .or_else(|| {
                rel.assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with(".zip"))
            })
            .or_else(|| {
                rel.assets
                    .iter()
                    .find(|a| !a.name.eq_ignore_ascii_case("sha256sums.txt"))
            })
    };

    let mut sha256 = None;
    if let Some(asset) = picked_asset {
        if let Some(sums_asset) = rel
            .assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case("sha256sums.txt"))
        {
            if let Ok(Ok(sums_resp)) = tokio::time::timeout(
                Duration::from_secs(8),
                client
                    .get(&sums_asset.browser_download_url)
                    .header("User-Agent", format!("Veloce/{current_version}"))
                    .send(),
            )
            .await
            {
                if sums_resp.status().is_success() {
                    if let Ok(sums_text) = sums_resp.text().await {
                        sha256 = parse_sha256sums_for(&sums_text, &asset.name);
                    }
                }
            }
        }
    }

    let latest = rel.tag_name.trim_start_matches(['v', 'V']).to_string();
    let has_update = is_newer_version(current_version, &latest);

    Ok(UpdateCheckResult {
        current_version: current_version.to_string(),
        latest_version: Some(latest),
        has_update,
        channel,
        notes: rel.body,
        download_url: picked_asset.map(|a| a.browser_download_url.clone()),
        sha256,
        minisig: None,
    })
}

/// Download an update package (using GitHub mirror fallback), verify SHA-256 and optional
/// Minisign signature, and persist it under `data_dir/updates/`.
pub async fn download_and_verify_update(
    client: &reqwest::Client,
    data_dir: &Path,
    check: &UpdateCheckResult,
    cfg: &UpdaterConfig,
    mirror_cfg: &GithubMirrorConfig,
    mirror_benches: &[MirrorBenchmarkResult],
) -> VeloceResult<String> {
    download_and_verify_update_with_progress(
        client,
        data_dir,
        check,
        cfg,
        mirror_cfg,
        mirror_benches,
        |_| {},
    )
    .await
}

/// Download an update package with live progress callbacks, then verify SHA-256 and optional Minisign signature.
pub async fn download_and_verify_update_with_progress<F>(
    client: &reqwest::Client,
    data_dir: &Path,
    check: &UpdateCheckResult,
    cfg: &UpdaterConfig,
    mirror_cfg: &GithubMirrorConfig,
    mirror_benches: &[MirrorBenchmarkResult],
    mut on_progress: F,
) -> VeloceResult<String>
where
    F: FnMut(UpdateProgressEvent),
{
    let dl_url = check
        .download_url
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| VeloceError::InvalidInput("更新信息中缺少下载地址".into()))?;

    let updates_dir = data_dir.join("updates");
    std::fs::create_dir_all(&updates_dir)?;
    let ver = check.latest_version.as_deref().unwrap_or("latest");
    let ext = if dl_url.to_ascii_lowercase().split('?').next().unwrap_or("").ends_with(".zip") {
        "zip"
    } else {
        "exe"
    };
    let out_path = updates_dir.join(format!("Veloce-{ver}-update.{ext}"));
    let tmp_path = out_path.with_extension(format!("{ext}.tmp"));

    let candidates = candidate_urls_for_download(dl_url, mirror_cfg, mirror_benches);
    let mut last_err = String::new();
    let mut bytes_downloaded = false;

    for url in candidates {
        let resp = match client
            .get(&url)
            .header("User-Agent", "Veloce-Updater/0.9")
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                last_err = format!("HTTP {}", r.status());
                continue;
            }
            Err(e) => {
                last_err = e.to_string();
                continue;
            }
        };

        let total_bytes = resp.content_length();
        let mut downloaded_bytes: u64 = 0;
        let mut last_emit = Instant::now();
        let mut last_emit_bytes: u64 = 0;

        on_progress(UpdateProgressEvent {
            stage: "downloading".to_string(),
            downloaded_bytes: 0,
            total_bytes,
            percent: 0,
        });

        let mut file = std::fs::File::create(&tmp_path)?;
        let mut stream = resp.bytes_stream();
        let mut err_opt = None;
        while let Some(chunk) = stream.next().await {
            match chunk {
                Ok(b) => {
                    if let Err(e) = file.write_all(&b) {
                        err_opt = Some(e.to_string());
                        break;
                    }
                    downloaded_bytes = downloaded_bytes.saturating_add(b.len() as u64);
                    if last_emit.elapsed() >= Duration::from_millis(120)
                        || downloaded_bytes.saturating_sub(last_emit_bytes) >= 131_072
                    {
                        let percent = total_bytes
                            .filter(|&t| t > 0)
                            .map(|t| ((downloaded_bytes.saturating_mul(100)) / t).min(99) as u8)
                            .unwrap_or(0);
                        on_progress(UpdateProgressEvent {
                            stage: "downloading".to_string(),
                            downloaded_bytes,
                            total_bytes,
                            percent,
                        });
                        last_emit = Instant::now();
                        last_emit_bytes = downloaded_bytes;
                    }
                }
                Err(e) => {
                    err_opt = Some(e.to_string());
                    break;
                }
            }
        }
        let _ = file.flush();
        drop(file);

        if let Some(e) = err_opt {
            last_err = e;
            let _ = std::fs::remove_file(&tmp_path);
            continue;
        }
        on_progress(UpdateProgressEvent {
            stage: "verifying".to_string(),
            downloaded_bytes,
            total_bytes: Some(total_bytes.unwrap_or(downloaded_bytes)),
            percent: 100,
        });
        bytes_downloaded = true;
        break;
    }

    if !bytes_downloaded {
        return Err(VeloceError::Network(format!("下载更新包失败: {last_err}")));
    }

    let data = std::fs::read(&tmp_path)?;
    if let Some(expected_sha) = check.sha256.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let actual_sha = hex::encode(Sha256::digest(&data));
        if !actual_sha.eq_ignore_ascii_case(expected_sha) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(VeloceError::IntegrityFailed(format!(
                "更新包 SHA-256 校验失败: 期望 {expected_sha}，实际 {actual_sha}"
            )));
        }
    }

    let pubkey = cfg.public_key.trim();
    if !pubkey.is_empty() {
        let sig = check
            .minisig
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                let _ = std::fs::remove_file(&tmp_path);
                VeloceError::IntegrityFailed("已配置 Minisign 公钥，但更新清单缺少签名字段".into())
            })?;
        if let Err(e) = verify_minisign_signature(pubkey, sig, &data) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(e);
        }
    }

    if out_path.exists() {
        let _ = std::fs::remove_file(&out_path);
    }
    std::fs::rename(&tmp_path, &out_path)?;
    Ok(out_path.to_string_lossy().to_string())
}

/// Safely extract a portable update ZIP into `stage_dir` using `enclosed_name()` (zip-slip guard)
/// and confirm `Veloce.exe` is present.
pub fn stage_portable_update_zip(zip_path: &Path, stage_dir: &Path) -> VeloceResult<()> {
    if stage_dir.exists() {
        std::fs::remove_dir_all(stage_dir)?;
    }
    std::fs::create_dir_all(stage_dir)?;

    let file = std::fs::File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| VeloceError::Internal(format!("无法读取便携更新压缩包: {e}")))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| VeloceError::Internal(format!("读取更新压缩包条目失败: {e}")))?;
        let Some(rel_path) = entry.enclosed_name() else {
            return Err(VeloceError::IntegrityFailed(
                "更新压缩包包含非法路径，已中止解压".into(),
            ));
        };
        let out_path = stage_dir.join(rel_path);
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path)?;
        } else {
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut dst = std::fs::File::create(&out_path)?;
            std::io::copy(&mut entry, &mut dst)?;
            dst.flush()?;
        }
    }

    if !stage_dir.join("Veloce.exe").is_file() {
        return Err(VeloceError::IntegrityFailed(
            "便携更新包中缺少 Veloce.exe，已中止覆盖更新".into(),
        ));
    }
    Ok(())
}
