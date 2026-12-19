use crate::db::Database;
use crate::error::{VeloceError, VeloceResult};
use crate::naming::validate_explicit_basename;
use crate::types::{HashAlgorithm, HashVerifyResult, PendingFsIntent, TaskStatus};
use md5::Md5;
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;
use uuid::Uuid;

const HASH_BUF_SIZE: usize = 128 * 1024;

/// Compute file digest asynchronously off the Tokio runtime threads.
pub async fn compute_file_hash(
    path: PathBuf,
    algorithm: HashAlgorithm,
    expected: Option<String>,
) -> VeloceResult<HashVerifyResult> {
    tokio::task::spawn_blocking(move || compute_file_hash_sync(&path, algorithm, expected))
        .await
        .map_err(|e| VeloceError::Internal(format!("Hash task join error: {e}")))?
}

fn compute_file_hash_sync(
    path: &Path,
    algorithm: HashAlgorithm,
    expected: Option<String>,
) -> VeloceResult<HashVerifyResult> {
    let started = Instant::now();
    let mut file = File::open(path)?;
    let mut buf = vec![0u8; HASH_BUF_SIZE];

    let digest = match algorithm {
        HashAlgorithm::Sha256 => {
            let mut hasher = Sha256::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            hex::encode(hasher.finalize())
        }
        HashAlgorithm::Sha512 => {
            let mut hasher = Sha512::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            hex::encode(hasher.finalize())
        }
        HashAlgorithm::Sha1 => {
            let mut hasher = Sha1::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            hex::encode(hasher.finalize())
        }
        HashAlgorithm::Md5 => {
            let mut hasher = Md5::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            hex::encode(hasher.finalize())
        }
    };

    let clean_expected = expected
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let matched = clean_expected.as_ref().map(|exp| exp == &digest);

    Ok(HashVerifyResult {
        algorithm,
        digest,
        expected: clean_expected,
        matched,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// Safely rename a completed single-file task without overwriting any existing file.
/// Records a SQLite filesystem intent before performing the OS rename so interrupted
/// renames are cleanly reconciled on startup.
pub fn atomic_exclusive_rename(
    db: &Database,
    task_id: &str,
    new_filename_raw: &str,
) -> VeloceResult<PathBuf> {
    let task = db
        .get_task(task_id)?
        .ok_or_else(|| VeloceError::TaskNotFound(task_id.to_string()))?;

    if task.status != TaskStatus::Completed {
        return Err(VeloceError::InvalidState(
            "Only completed tasks can be renamed".into(),
        ));
    }

    let safe_name = validate_explicit_basename(new_filename_raw)?;
    let dir = PathBuf::from(&task.save_dir);
    let src = dir.join(&task.filename);
    let dst = dir.join(&safe_name);

    if src == dst {
        return Ok(dst);
    }
    if !src.exists() {
        return Err(VeloceError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("Source file does not exist: {}", src.display()),
        )));
    }
    if dst.exists() {
        return Err(VeloceError::FileExists(dst.display().to_string()));
    }

    let intent = PendingFsIntent {
        id: Uuid::now_v7().to_string(),
        task_id: task.id.clone(),
        op_type: "rename".to_string(),
        src_path: src.to_string_lossy().to_string(),
        dst_path: dst.to_string_lossy().to_string(),
        created_at: chrono::Utc::now().timestamp_millis(),
    };
    db.insert_fs_intent(&intent)?;

    // Perform OS rename; on error remove intent
    if let Err(err) = std::fs::rename(&src, &dst) {
        let _ = db.delete_fs_intent(&intent.id);
        return Err(VeloceError::Io(err));
    }

    db.update_task_filename(&task.id, &safe_name)?;
    db.delete_fs_intent(&intent.id)?;

    Ok(dst)
}
