use crate::error::{VeloceError, VeloceResult};
use crate::types::ExtractResult;
use flate2::read::GzDecoder;
use std::fs::File;
use std::path::{Component, Path, PathBuf};
use tracing::{info, warn};

/// Return `true` if the filename matches an archive format supported for extraction.
pub fn is_supported_archive(filename: &str) -> bool {
    let lower = filename.trim().to_ascii_lowercase();
    lower.ends_with(".zip")
        || lower.ends_with(".7z")
        || lower.ends_with(".tar")
        || lower.ends_with(".tar.gz")
        || lower.ends_with(".tgz")
}

/// Strip archive extension to build a clean subfolder name.
pub fn archive_stem(filename: &str) -> String {
    let lower = filename.to_ascii_lowercase();
    let trimmed = if lower.ends_with(".tar.gz") {
        &filename[..filename.len().saturating_sub(7)]
    } else if lower.ends_with(".tgz") || lower.ends_with(".zip") || lower.ends_with(".tar") {
        &filename[..filename.len().saturating_sub(4)]
    } else if lower.ends_with(".7z") {
        &filename[..filename.len().saturating_sub(3)]
    } else {
        filename
    };
    let clean = trimmed.trim().trim_matches('.');
    if clean.is_empty() {
        "extracted".to_string()
    } else {
        clean.to_string()
    }
}

/// Strict Zip-Slip protection: reject parent traversal (`..`), root prefixes, and Windows drive
/// components so archive entries can never write outside `dest_root`.
pub fn safe_extract_path(dest_root: &Path, entry_rel: &str) -> VeloceResult<PathBuf> {
    let normalized = entry_rel.replace('\\', "/");
    let rel_path = Path::new(&normalized);
    let mut safe_rel = PathBuf::new();

    for comp in rel_path.components() {
        match comp {
            Component::Normal(part) => {
                let s = part.to_string_lossy();
                if s.contains(':') {
                    return Err(VeloceError::InvalidFilename(format!(
                        "压缩包条目包含非法盘符路径: {entry_rel}"
                    )));
                }
                safe_rel.push(part);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(VeloceError::InvalidFilename(format!(
                    "已拦截越权解压路径 (Zip-Slip): {entry_rel}"
                )));
            }
        }
    }

    Ok(dest_root.join(safe_rel))
}

/// Extract `.zip`, `.7z`, `.tar`, `.tar.gz`, or `.tgz` safely into `dest_dir` (or a subfolder).
/// Only moves the archive to system trash after extraction succeeds completely.
pub fn extract_archive(
    archive_path: &Path,
    dest_dir: &Path,
    create_subfolder: bool,
    delete_archive_to_trash: bool,
) -> VeloceResult<ExtractResult> {
    if !archive_path.is_file() {
        return Err(VeloceError::InvalidInput(format!(
            "压缩包不存在: {}",
            archive_path.display()
        )));
    }
    let fname = archive_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("archive");
    let lower = fname.to_ascii_lowercase();

    let output_dir = if create_subfolder {
        dest_dir.join(archive_stem(fname))
    } else {
        dest_dir.to_path_buf()
    };
    std::fs::create_dir_all(&output_dir)?;

    let files_extracted = if lower.ends_with(".zip") {
        extract_zip(archive_path, &output_dir)?
    } else if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        extract_tar_gz(archive_path, &output_dir)?
    } else if lower.ends_with(".tar") {
        extract_tar(archive_path, &output_dir)?
    } else if lower.ends_with(".7z") {
        extract_7z(archive_path, &output_dir)?
    } else {
        return Err(VeloceError::InvalidInput(format!("不支持的压缩格式: {fname}")));
    };

    if delete_archive_to_trash {
        if let Err(err) = trash::delete(archive_path) {
            warn!(error = %err, path = %archive_path.display(), "Move extracted archive to trash failed");
        }
    }

    info!(
        archive = %archive_path.display(),
        output = %output_dir.display(),
        files = files_extracted,
        "Archive extracted cleanly"
    );

    Ok(ExtractResult {
        archive_path: archive_path.to_string_lossy().to_string(),
        output_dir: output_dir.to_string_lossy().to_string(),
        files_extracted,
    })
}

fn extract_zip(archive_path: &Path, output_dir: &Path) -> VeloceResult<usize> {
    let file = File::open(archive_path)?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|e| VeloceError::Internal(format!("打开 ZIP 失败: {e}")))?;

    let mut count = 0usize;
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| VeloceError::Internal(format!("读取 ZIP 条目失败: {e}")))?;
        let target = safe_extract_path(output_dir, entry.name())?;
        if entry.is_dir() || entry.name().ends_with('/') {
            std::fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = File::create(&target)?;
        std::io::copy(&mut entry, &mut out)?;
        count += 1;
    }
    Ok(count)
}

fn extract_tar_reader<R: std::io::Read>(reader: R, output_dir: &Path) -> VeloceResult<usize> {
    let mut archive = tar::Archive::new(reader);
    let entries = archive
        .entries()
        .map_err(|e| VeloceError::Internal(format!("读取 TAR 目录失败: {e}")))?;

    let mut count = 0usize;
    for entry_res in entries {
        let mut entry = entry_res
            .map_err(|e| VeloceError::Internal(format!("读取 TAR 条目失败: {e}")))?;
        let rel = entry
            .path()
            .map_err(|e| VeloceError::Internal(format!("解析 TAR 路径失败: {e}")))?
            .to_string_lossy()
            .to_string();
        let target = safe_extract_path(output_dir, &rel)?;
        let entry_type = entry.header().entry_type();
        if entry_type.is_dir() {
            std::fs::create_dir_all(&target)?;
            continue;
        }
        if !entry_type.is_file() {
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = File::create(&target)?;
        std::io::copy(&mut entry, &mut out)?;
        count += 1;
    }
    Ok(count)
}

fn extract_tar(archive_path: &Path, output_dir: &Path) -> VeloceResult<usize> {
    let file = File::open(archive_path)?;
    extract_tar_reader(file, output_dir)
}

fn extract_tar_gz(archive_path: &Path, output_dir: &Path) -> VeloceResult<usize> {
    let file = File::open(archive_path)?;
    let gz = GzDecoder::new(file);
    extract_tar_reader(gz, output_dir)
}

fn extract_7z(archive_path: &Path, output_dir: &Path) -> VeloceResult<usize> {
    let mut count = 0usize;
    let out_root = output_dir.to_path_buf();
    let res = sevenz_rust::decompress_file_with_extract_fn(
        archive_path,
        output_dir,
        |entry, reader, _dest| {
            let safe_target = match safe_extract_path(&out_root, entry.name()) {
                Ok(p) => p,
                Err(e) => return Err(sevenz_rust::Error::other(e.to_string())),
            };
            if entry.is_directory() {
                std::fs::create_dir_all(&safe_target)?;
                return Ok(true);
            }
            if let Some(parent) = safe_target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut out = File::create(&safe_target)?;
            std::io::copy(reader, &mut out)?;
            count += 1;
            Ok(true)
        },
    );
    res.map_err(|e| VeloceError::Internal(format!("解压 7z 失败: {e}")))?;
    Ok(count)
}
