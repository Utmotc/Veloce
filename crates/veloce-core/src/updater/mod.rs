use crate::error::{VeloceError, VeloceResult};
use crate::network::mirror::candidate_urls_for_download;
use crate::types::{
    GithubMirrorConfig, MirrorBenchmarkResult, UpdateCheckResult, UpdateManifest,
    UpdateProgressEvent, UpdaterConfig,
};
use futures_util::stream::FuturesUnordered;
use futures_util::StreamExt;
use minisign_verify::{PublicKey, Signature};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

/// Default update source: a static manifest uploaded with every GitHub Release.
/// It is fetched through the built-in GitHub mirrors first (see `check_for_updates_with_options`),
/// so update checks never depend on the rate-limited GitHub REST API.
pub const DEFAULT_UPDATE_MANIFEST_URL: &str =
    "https://github.com/Utmotc/Veloce/releases/latest/download/latest.json";

const MANIFEST_ATTEMPT_TIMEOUT: Duration = Duration::from_secs(12);
const UPDATE_ASSET_HEADERS_TIMEOUT: Duration = Duration::from_secs(12);
const UPDATE_ASSET_IDLE_TIMEOUT: Duration = if cfg!(test) {
    Duration::from_millis(250)
} else {
    Duration::from_secs(20)
};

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

fn non_empty(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

/// Rank release assets so installed builds prefer `-setup.exe` and portable builds
/// prefer `-portable.zip`, while ignoring metadata files uploaded alongside them.
fn preferred_asset_index<T>(
    assets: &[T],
    prefer_portable: bool,
    name_of: impl Fn(&T) -> String,
) -> Option<usize> {
    let mut best: Option<(u8, usize)> = None;
    for (idx, asset) in assets.iter().enumerate() {
        let name = name_of(asset).to_ascii_lowercase();
        if name == "sha256sums.txt" || name == "latest.json" || name.ends_with(".minisig") {
            continue;
        }
        let rank = if prefer_portable {
            if name.ends_with("-portable.zip") {
                0
            } else if name.ends_with(".zip") {
                1
            } else if name.ends_with("-setup.exe") {
                2
            } else if name.ends_with(".exe") {
                3
            } else {
                4
            }
        } else if name.ends_with("-setup.exe") {
            0
        } else if name.ends_with(".exe") {
            1
        } else if name.ends_with("-portable.zip") {
            2
        } else if name.ends_with(".zip") {
            3
        } else {
            4
        };
        if best.is_none_or(|(best_rank, _)| rank < best_rank) {
            best = Some((rank, idx));
        }
    }
    best.map(|(_, idx)| idx)
}

struct SelectedManifestAsset {
    url: String,
    sha256: Option<String>,
    minisig: Option<String>,
}

fn select_manifest_asset(
    manifest: &UpdateManifest,
    prefer_portable: bool,
) -> Option<SelectedManifestAsset> {
    if let Some(idx) = preferred_asset_index(&manifest.assets, prefer_portable, |a| a.name.clone())
    {
        let asset = &manifest.assets[idx];
        let url = asset.url.trim();
        if !url.is_empty() {
            let is_primary = manifest.download_url.trim().is_empty()
                || manifest.download_url.trim() == url;
            return Some(SelectedManifestAsset {
                url: url.to_string(),
                sha256: non_empty(&asset.sha256)
                    .or_else(|| is_primary.then(|| non_empty(&manifest.sha256)).flatten()),
                minisig: non_empty(&asset.minisig)
                    .or_else(|| is_primary.then(|| non_empty(&manifest.minisig)).flatten()),
            });
        }
    }

    // Legacy single-asset manifest (and compatibility with custom v1 manifests).
    let url = manifest.download_url.trim();
    if url.is_empty() {
        return None;
    }
    Some(SelectedManifestAsset {
        url: url.to_string(),
        sha256: non_empty(&manifest.sha256),
        minisig: non_empty(&manifest.minisig),
    })
}

fn update_result_from_manifest(
    manifest: UpdateManifest,
    current_version: &str,
    channel: &str,
    prefer_portable: bool,
) -> UpdateCheckResult {
    if channel == "stable" && manifest.channel.eq_ignore_ascii_case("beta") {
        return UpdateCheckResult {
            current_version: current_version.to_string(),
            latest_version: Some(manifest.version),
            has_update: false,
            channel: channel.to_string(),
            notes: "当前稳定通道忽略 beta 测试版本".to_string(),
            download_url: None,
            sha256: None,
            minisig: None,
        };
    }

    let has_update = is_newer_version(current_version, &manifest.version);
    let selected = select_manifest_asset(&manifest, prefer_portable);
    UpdateCheckResult {
        current_version: current_version.to_string(),
        latest_version: Some(manifest.version),
        has_update,
        channel: channel.to_string(),
        notes: manifest.notes,
        download_url: selected.as_ref().map(|a| a.url.clone()),
        sha256: selected.as_ref().and_then(|a| a.sha256.clone()),
        minisig: selected.as_ref().and_then(|a| a.minisig.clone()),
    }
}

async fn fetch_manifest_body(
    client: &reqwest::Client,
    url: &str,
    user_agent: &str,
) -> Result<String, String> {
    let send = client
        .get(url)
        .header("User-Agent", user_agent)
        .header("Accept", "application/json")
        .header("Cache-Control", "no-cache")
        .send();
    let resp = match tokio::time::timeout(MANIFEST_ATTEMPT_TIMEOUT, send).await {
        Ok(Ok(resp)) => resp,
        Ok(Err(err)) => return Err(err.to_string()),
        Err(_) => return Err("请求超时".to_string()),
    };
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    match tokio::time::timeout(MANIFEST_ATTEMPT_TIMEOUT, resp.text()).await {
        Ok(Ok(body)) => Ok(body),
        Ok(Err(err)) => Err(err.to_string()),
        Err(_) => Err("读取响应超时".to_string()),
    }
}

/// Legacy compatibility: parse a GitHub Releases API response (single object or array).
async fn update_result_from_github_release_api(
    client: &reqwest::Client,
    body: &str,
    current_version: &str,
    channel: &str,
    prefer_portable: bool,
) -> Result<UpdateCheckResult, String> {
    let releases: Vec<GithubRelease> = if let Ok(list) = serde_json::from_str(body) {
        list
    } else {
        vec![serde_json::from_str(body)
            .map_err(|e| format!("无法解析更新清单 JSON: {e}"))?]
    };

    let selected = releases
        .into_iter()
        .find(|r| !r.draft && (channel == "beta" || !r.prerelease));

    let Some(rel) = selected else {
        return Ok(UpdateCheckResult {
            current_version: current_version.to_string(),
            latest_version: Some(current_version.to_string()),
            has_update: false,
            channel: channel.to_string(),
            notes: "暂无已发布的远端版本".to_string(),
            download_url: None,
            sha256: None,
            minisig: None,
        });
    };

    let picked_idx = preferred_asset_index(&rel.assets, prefer_portable, |a| a.name.clone());
    let picked_asset = picked_idx.map(|idx| &rel.assets[idx]);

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
                        sha256 = parse_sha256sums_for(&sums_text, asset.name.as_str());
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
        channel: channel.to_string(),
        notes: rel.body,
        download_url: picked_asset.map(|a| a.browser_download_url.clone()),
        sha256,
        minisig: None,
    })
}

/// Check for updates from the static release manifest (default) or a custom Veloce
/// manifest / GitHub Releases API URL. Mirrors from `mirror_cfg` are tried first for
/// GitHub URLs, concurrently, with the direct origin included as fallback.
pub async fn check_for_updates_with_options(
    client: &reqwest::Client,
    current_version: &str,
    cfg: &UpdaterConfig,
    prefer_portable: bool,
    mirror_cfg: &GithubMirrorConfig,
    mirror_benches: &[MirrorBenchmarkResult],
) -> VeloceResult<UpdateCheckResult> {
    let manifest_url = if cfg.manifest_url.trim().is_empty() {
        DEFAULT_UPDATE_MANIFEST_URL
    } else {
        cfg.manifest_url.trim()
    };
    let candidates = candidate_urls_for_download(manifest_url, mirror_cfg, mirror_benches);
    check_for_updates_from_candidates(client, current_version, cfg, prefer_portable, candidates)
        .await
}

/// Fetch and parse a manifest from an explicit ordered candidate list.
/// Requests are hedged concurrently so a dead mirror only delays the check until
/// another candidate answers; the first valid manifest/API response wins.
pub(crate) async fn check_for_updates_from_candidates(
    client: &reqwest::Client,
    current_version: &str,
    cfg: &UpdaterConfig,
    prefer_portable: bool,
    candidates: Vec<String>,
) -> VeloceResult<UpdateCheckResult> {
    let channel = if cfg.channel.eq_ignore_ascii_case("beta") {
        "beta".to_string()
    } else {
        "stable".to_string()
    };

    let user_agent = format!("Veloce/{current_version}");

    let mut pending = FuturesUnordered::new();
    for url in candidates {
        let client_c = client.clone();
        let user_agent_c = user_agent.clone();
        pending.push(async move {
            let result = fetch_manifest_body(&client_c, &url, &user_agent_c).await;
            (url, result)
        });
    }

    let mut failures: Vec<String> = Vec::new();
    while let Some((url, result)) = pending.next().await {
        match result {
            Ok(body) => {
                if let Ok(manifest) = serde_json::from_str::<UpdateManifest>(&body) {
                    if !manifest.version.trim().is_empty() {
                        return Ok(update_result_from_manifest(
                            manifest,
                            current_version,
                            &channel,
                            prefer_portable,
                        ));
                    }
                    failures.push(format!("{url}: 更新清单缺少 version"));
                    continue;
                }
                match update_result_from_github_release_api(
                    client,
                    &body,
                    current_version,
                    &channel,
                    prefer_portable,
                )
                .await
                {
                    Ok(result) => return Ok(result),
                    Err(err) => failures.push(format!("{url}: {err}")),
                }
            }
            Err(err) => failures.push(format!("{url}: {err}")),
        }
    }

    Err(VeloceError::Network(format!(
        "检查更新失败，所有更新源均不可用：{}",
        failures.join("；")
    )))
}

/// Convenience wrapper using the built-in mirrors for GitHub URLs.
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
    let mirror_cfg = GithubMirrorConfig::default();
    check_for_updates_with_options(
        client,
        current_version,
        cfg,
        prefer_portable,
        &mirror_cfg,
        &[],
    )
    .await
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
        let send = client
            .get(&url)
            .header("User-Agent", format!("Veloce-Updater/{}", check.current_version))
            .send();
        let resp = match tokio::time::timeout(UPDATE_ASSET_HEADERS_TIMEOUT, send).await {
            Ok(Ok(r)) if r.status().is_success() => r,
            Ok(Ok(r)) => {
                last_err = format!("HTTP {}", r.status());
                continue;
            }
            Ok(Err(e)) => {
                last_err = e.to_string();
                continue;
            }
            Err(_) => {
                last_err = format!("{url}: 请求超时");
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
        loop {
            let next_chunk = match tokio::time::timeout(UPDATE_ASSET_IDLE_TIMEOUT, stream.next()).await
            {
                Ok(next) => next,
                Err(_) => {
                    err_opt = Some(format!(
                        "{url}: 更新包下载超时（节点长时间无数据），自动切换下一节点"
                    ));
                    break;
                }
            };
            let Some(chunk) = next_chunk else {
                break;
            };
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
