use crate::error::{VeloceError, VeloceResult};
use crate::network::mirror::candidate_urls_for_download;
use crate::types::{FfmpegStatus, GithubMirrorConfig, MirrorBenchmarkResult};
use futures_util::StreamExt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::process::Command;
use tracing::info;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const MANAGED_FFMPEG_WIN64_URL: &str =
    "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";

pub fn managed_ffmpeg_path(data_dir: &Path) -> PathBuf {
    let bin = data_dir.join("bin");
    if cfg!(windows) {
        bin.join("ffmpeg.exe")
    } else {
        bin.join("ffmpeg")
    }
}

pub fn detect_ffmpeg(data_dir: &Path) -> FfmpegStatus {
    let managed = managed_ffmpeg_path(data_dir);
    if managed.is_file() {
        let version = probe_ffmpeg_version(&managed);
        return FfmpegStatus {
            available: true,
            source: "managed".to_string(),
            path: Some(managed.to_string_lossy().to_string()),
            version,
        };
    }

    let sys_bin = Path::new(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
    if let Some(version) = probe_ffmpeg_version(sys_bin) {
        return FfmpegStatus {
            available: true,
            source: "system".to_string(),
            path: Some(sys_bin.to_string_lossy().to_string()),
            version: Some(version),
        };
    }

    FfmpegStatus {
        available: false,
        source: "none".to_string(),
        path: None,
        version: None,
    }
}

fn probe_ffmpeg_version(path: &Path) -> Option<String> {
    let mut cmd = std::process::Command::new(path);
    cmd.arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines().next().map(|s| s.trim().to_string())
}

/// Download the BtbN Windows x64 static FFmpeg archive (using GitHub mirror fallback) and extract
/// `ffmpeg.exe` into `data_dir/bin/`.
pub async fn download_managed_ffmpeg(
    client: &reqwest::Client,
    data_dir: &Path,
    mirror_cfg: &GithubMirrorConfig,
    mirror_benches: &[MirrorBenchmarkResult],
) -> VeloceResult<FfmpegStatus> {
    if !cfg!(windows) {
        return Err(VeloceError::InvalidInput(
            "当前仅内置 Windows x64 自动下载 FFmpeg，其他平台请通过系统包管理器安装".into(),
        ));
    }

    let bin_dir = data_dir.join("bin");
    std::fs::create_dir_all(&bin_dir)?;
    let zip_path = bin_dir.join("ffmpeg-download.zip");
    let out_exe = managed_ffmpeg_path(data_dir);

    let candidates = candidate_urls_for_download(MANAGED_FFMPEG_WIN64_URL, mirror_cfg, mirror_benches);
    let mut last_err = String::new();
    let mut downloaded_ok = false;

    for url in candidates {
        info!(url = %url, "Downloading managed FFmpeg archive");
        let resp = match client
            .get(&url)
            .header("User-Agent", "Veloce/0.1")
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

        let mut file = match std::fs::File::create(&zip_path) {
            Ok(f) => f,
            Err(e) => return Err(VeloceError::Io(e)),
        };

        let mut stream = resp.bytes_stream();
        let mut stream_err = None;
        while let Some(chunk) = stream.next().await {
            match chunk {
                Ok(bytes) => {
                    if let Err(e) = file.write_all(&bytes) {
                        stream_err = Some(e.to_string());
                        break;
                    }
                }
                Err(e) => {
                    stream_err = Some(e.to_string());
                    break;
                }
            }
        }
        let _ = file.flush();
        drop(file);

        if let Some(err) = stream_err {
            last_err = err;
            let _ = std::fs::remove_file(&zip_path);
            continue;
        }
        downloaded_ok = true;
        break;
    }

    if !downloaded_ok {
        return Err(VeloceError::Network(format!(
            "FFmpeg 自动下载失败: {last_err}"
        )));
    }

    let zip_clone = zip_path.clone();
    let out_clone = out_exe.clone();
    let extract_res = tokio::task::spawn_blocking(move || -> VeloceResult<()> {
        let f = std::fs::File::open(&zip_clone)?;
        let mut archive = zip::ZipArchive::new(f)
            .map_err(|e| VeloceError::Internal(format!("解压 FFmpeg ZIP 失败: {e}")))?;

        for i in 0..archive.len() {
            let mut entry = archive
                .by_index(i)
                .map_err(|e| VeloceError::Internal(format!("读取 FFmpeg ZIP 条目失败: {e}")))?;
            let name = entry.name().replace('\\', "/");
            if name.ends_with("/bin/ffmpeg.exe") || name.eq_ignore_ascii_case("ffmpeg.exe") {
                let tmp_exe = out_clone.with_extension("exe.tmp");
                let mut dst = std::fs::File::create(&tmp_exe)?;
                std::io::copy(&mut entry, &mut dst)?;
                dst.flush()?;
                drop(dst);
                if out_clone.exists() {
                    let _ = std::fs::remove_file(&out_clone);
                }
                std::fs::rename(&tmp_exe, &out_clone)?;
                return Ok(());
            }
        }
        Err(VeloceError::Internal("ZIP 包中未找到 bin/ffmpeg.exe".into()))
    })
    .await
    .map_err(|e| VeloceError::Internal(format!("解压任务异常: {e}")))?;

    let _ = std::fs::remove_file(&zip_path);
    extract_res?;

    Ok(detect_ffmpeg(data_dir))
}

/// Remove the Veloce-managed FFmpeg binary and any leftover temp files under `data_dir/bin/`.
pub fn uninstall_managed_ffmpeg(data_dir: &Path) -> VeloceResult<FfmpegStatus> {
    let bin_dir = data_dir.join("bin");
    let managed = managed_ffmpeg_path(data_dir);
    for candidate in [
        managed,
        bin_dir.join("ffmpeg-download.zip"),
        bin_dir.join("ffmpeg.exe.tmp"),
        bin_dir.join("ffmpeg.tmp"),
    ] {
        if candidate.is_file() {
            std::fs::remove_file(&candidate)?;
        }
    }
    if bin_dir.is_dir() {
        let _ = std::fs::remove_dir(&bin_dir);
    }
    Ok(detect_ffmpeg(data_dir))
}

/// Lossless remux (`-c copy`) using strictly allowlisted arguments and zero shell invocation.
pub async fn remux_lossless(
    ffmpeg_path: &Path,
    video_input: &Path,
    audio_input: Option<&Path>,
    output_path: &Path,
    is_mp4: bool,
) -> VeloceResult<()> {
    let mut cmd = Command::new(ffmpeg_path);
    cmd.arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-i")
        .arg(video_input);

    if let Some(audio) = audio_input {
        cmd.arg("-i").arg(audio);
    }

    cmd.arg("-c").arg("copy");
    if is_mp4 {
        cmd.arg("-movflags").arg("+faststart");
    }
    cmd.arg(output_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = cmd
        .output()
        .await
        .map_err(|e| VeloceError::Internal(format!("启动 FFmpeg 失败: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(VeloceError::Internal(format!(
            "FFmpeg 无损封装失败: {}",
            stderr.trim()
        )));
    }
    Ok(())
}
