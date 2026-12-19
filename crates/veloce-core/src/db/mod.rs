use crate::config::default_preferences;
use crate::error::{VeloceError, VeloceResult};
use crate::types::{
    CategoryRule, DbIntegrityReport, DirectoryMode, InstalledExtension, PendingFsIntent,
    Preferences, SegmentRecord, SegmentState, SpeedSchedule, TaskProtocol, TaskRecord, TaskStatus,
    VaultAccountRow,
};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use tracing::{info, warn};

const SCHEMA_V1: &str = r#"
CREATE TABLE IF NOT EXISTS schema_meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS tasks (
    id               TEXT PRIMARY KEY,
    protocol         TEXT NOT NULL,
    status           TEXT NOT NULL,
    url              TEXT NOT NULL,
    resolved_url     TEXT,
    filename         TEXT NOT NULL,
    save_dir         TEXT NOT NULL,
    temp_path        TEXT,
    total_bytes      INTEGER,
    downloaded_bytes INTEGER NOT NULL DEFAULT 0,
    max_connections  INTEGER NOT NULL DEFAULT 8,
    speed_limit_bps  INTEGER NOT NULL DEFAULT 0,
    etag             TEXT,
    last_modified    TEXT,
    headers_json     TEXT NOT NULL DEFAULT '{}',
    referer          TEXT,
    resumable        INTEGER NOT NULL DEFAULT 0,
    checksum_sha256  TEXT,
    error_code       TEXT,
    error_message    TEXT,
    priority         INTEGER NOT NULL DEFAULT 0,
    created_at       INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL,
    completed_at     INTEGER
);

CREATE INDEX IF NOT EXISTS idx_tasks_status_updated ON tasks(status, updated_at DESC);

CREATE TABLE IF NOT EXISTS task_segments (
    task_id      TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    segment_idx  INTEGER NOT NULL,
    start_byte   INTEGER NOT NULL,
    current_byte INTEGER NOT NULL,
    end_byte     INTEGER NOT NULL,
    state        TEXT NOT NULL,
    chunk_sha256 TEXT,
    PRIMARY KEY (task_id, segment_idx)
);

CREATE TABLE IF NOT EXISTS category_rules (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    extensions_json TEXT NOT NULL,
    directory_mode  TEXT NOT NULL,
    target_dir      TEXT NOT NULL,
    enabled         INTEGER NOT NULL DEFAULT 1,
    sort_order      INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS pending_fs_intents (
    id         TEXT PRIMARY KEY,
    task_id    TEXT NOT NULL,
    op_type    TEXT NOT NULL,
    src_path   TEXT NOT NULL,
    dst_path   TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS preferences (
    key        TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS speed_schedules (
    id           TEXT PRIMARY KEY,
    name         TEXT NOT NULL,
    days_mask    INTEGER NOT NULL,
    start_minute INTEGER NOT NULL,
    end_minute   INTEGER NOT NULL,
    download_bps INTEGER NOT NULL,
    enabled      INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS vault_accounts (
    id                   TEXT PRIMARY KEY,
    site_key             TEXT NOT NULL,
    display_name         TEXT NOT NULL,
    domain               TEXT NOT NULL,
    auth_type            TEXT NOT NULL,
    is_primary           INTEGER NOT NULL DEFAULT 0,
    encrypted_secret_b64 TEXT NOT NULL,
    nonce_b64            TEXT NOT NULL,
    created_at           INTEGER NOT NULL,
    updated_at           INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_vault_site_key ON vault_accounts(site_key, is_primary DESC);

CREATE TABLE IF NOT EXISTS extensions (
    id            TEXT PRIMARY KEY,
    manifest_json TEXT NOT NULL,
    install_dir   TEXT NOT NULL,
    enabled       INTEGER NOT NULL DEFAULT 1,
    installed_at  INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS extension_storage (
    extension_id TEXT NOT NULL,
    storage_key  TEXT NOT NULL,
    value_json   TEXT NOT NULL,
    updated_at   INTEGER NOT NULL,
    PRIMARY KEY (extension_id, storage_key)
);
"#;

pub struct Database {
    cipher: Option<crate::vault::HeaderCipher>,
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open(path: &Path) -> VeloceResult<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        conn.execute_batch(SCHEMA_V1)?;
        ensure_tasks_metadata_column(&conn)?;

        let cipher = crate::vault::HeaderCipher::open(path.parent().unwrap_or(Path::new(".")))?;
        // Upgrade legacy rows atomically before any snapshots or workers can read them.
        let legacy = {
            let mut stmt = conn.prepare(
                "SELECT id, headers_json FROM tasks WHERE headers_json <> '{}' AND headers_json NOT LIKE 'enc:v1:%'"
            )?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        if !legacy.is_empty() {
            conn.pragma_update(None, "secure_delete", true)?;
            let tx = conn.unchecked_transaction()?;
            for (id, json) in legacy {
                let _: HashMap<String, String> = serde_json::from_str(&json)?;
                tx.execute("UPDATE tasks SET headers_json=?1 WHERE id=?2",
                    params![cipher.seal(&id, &json)?, id])?;
            }
            tx.commit()?;
            conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        }
        let db = Self {
            cipher: Some(cipher),
            conn: Mutex::new(conn),
        };
        db.seed_default_categories_if_empty()?;
        db.reconcile_fs_intents()?;
        Ok(db)
    }

    /// CLI inspection never runs migrations, reconciles files, or opens the vault.
    pub fn open_read_only(path: &Path) -> VeloceResult<Self> {
        let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        Ok(Self { conn: Mutex::new(conn), cipher: None })
    }

    fn encode_headers(&self, task: &TaskRecord) -> VeloceResult<String> {
        let cipher = self.cipher.as_ref().ok_or_else(|| VeloceError::InvalidState("只读数据库".into()))?;
        cipher.seal(&task.id, &serde_json::to_string(&task.headers)?)
    }

    fn lock(&self) -> VeloceResult<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| VeloceError::Internal("SQLite mutex poisoned".into()))
    }

    fn seed_default_categories_if_empty(&self) -> VeloceResult<()> {
        let conn = self.lock()?;
        let count: i64 =
            conn.query_row("SELECT COUNT(*) FROM category_rules", [], |r| r.get(0))?;
        if count > 0 {
            return Ok(());
        }

        let defaults = vec![
            ("cat-videos", "视频", vec!["mp4", "mkv", "mov", "avi", "webm", "flv", "ts"], "Videos", 10),
            ("cat-audio", "音频", vec!["mp3", "flac", "wav", "aac", "ogg", "m4a"], "Audio", 20),
            ("cat-images", "图片", vec!["png", "jpg", "jpeg", "webp", "gif", "svg", "avif"], "Images", 30),
            ("cat-docs", "文档", vec!["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "md", "txt", "epub"], "Documents", 40),
            ("cat-archives", "压缩包", vec!["zip", "rar", "7z", "tar", "gz", "bz2", "xz", "zst"], "Archives", 50),
            ("cat-programs", "安装包", vec!["exe", "msi", "dmg", "pkg", "deb", "rpm", "appimage", "apk", "iso"], "Programs", 60),
        ];

        for (id, name, exts, dir, order) in defaults {
            let exts_json = serde_json::to_string(&exts)?;
            conn.execute(
                "INSERT INTO category_rules (id, name, extensions_json, directory_mode, target_dir, enabled, sort_order)
                 VALUES (?1, ?2, ?3, 'relative', ?4, 1, ?5)",
                params![id, name, exts_json, dir, order],
            )?;
        }
        Ok(())
    }

    /// Reconcile any interrupted filesystem rename intents recorded prior to an unexpected crash.
    pub fn reconcile_fs_intents(&self) -> VeloceResult<()> {
        let intents = self.list_fs_intents()?;
        for intent in intents {
            if intent.op_type == "rename" {
                let src = Path::new(&intent.src_path);
                let dst = Path::new(&intent.dst_path);
                if !src.exists() && dst.exists() {
                    if let Some(new_name) = dst.file_name().and_then(|s| s.to_str()) {
                        info!(
                            task_id = %intent.task_id,
                            new_name = %new_name,
                            "Reconciling interrupted rename intent in SQLite"
                        );
                        let _ = self.update_task_filename(&intent.task_id, new_name);
                    }
                } else {
                    warn!(
                        intent_id = %intent.id,
                        "Cleaning up uncompleted filesystem rename intent"
                    );
                }
            }
            self.delete_fs_intent(&intent.id)?;
        }
        Ok(())
    }

    pub fn insert_fs_intent(&self, intent: &PendingFsIntent) -> VeloceResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO pending_fs_intents (id, task_id, op_type, src_path, dst_path, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                intent.id,
                intent.task_id,
                intent.op_type,
                intent.src_path,
                intent.dst_path,
                intent.created_at
            ],
        )?;
        Ok(())
    }

    pub fn delete_fs_intent(&self, id: &str) -> VeloceResult<()> {
        let conn = self.lock()?;
        conn.execute("DELETE FROM pending_fs_intents WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn list_fs_intents(&self) -> VeloceResult<Vec<PendingFsIntent>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, task_id, op_type, src_path, dst_path, created_at FROM pending_fs_intents",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(PendingFsIntent {
                id: row.get(0)?,
                task_id: row.get(1)?,
                op_type: row.get(2)?,
                src_path: row.get(3)?,
                dst_path: row.get(4)?,
                created_at: row.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn insert_task(&self, task: &TaskRecord) -> VeloceResult<()> {
        let conn = self.lock()?;
        let headers_json = self.encode_headers(task)?;
        conn.execute(
            "INSERT INTO tasks (
                id, protocol, status, url, resolved_url, filename, save_dir, temp_path,
                total_bytes, downloaded_bytes, max_connections, speed_limit_bps,
                etag, last_modified, headers_json, referer, resumable, checksum_sha256,
                error_code, error_message, priority, metadata_json, created_at, updated_at, completed_at
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                ?9, ?10, ?11, ?12,
                ?13, ?14, ?15, ?16, ?17, ?18,
                ?19, ?20, ?21, ?22, ?23, ?24, ?25
            )",
            params![
                task.id,
                task.protocol.as_str(),
                task.status.as_str(),
                task.url,
                task.resolved_url,
                task.filename,
                task.save_dir,
                task.temp_path,
                task.total_bytes.map(|v| v as i64),
                task.downloaded_bytes as i64,
                task.max_connections as i64,
                task.speed_limit_bps as i64,
                task.etag,
                task.last_modified,
                headers_json,
                task.referer,
                if task.resumable { 1 } else { 0 },
                task.checksum_sha256,
                task.error_code,
                task.error_message,
                task.priority,
                task.metadata_json,
                task.created_at,
                task.updated_at,
                task.completed_at,
            ],
        )?;
        Ok(())
    }

    pub fn update_task(&self, task: &TaskRecord) -> VeloceResult<()> {
        let conn = self.lock()?;
        let headers_json = self.encode_headers(task)?;
        conn.execute(
            "UPDATE tasks SET
                status = ?2,
                resolved_url = ?3,
                filename = ?4,
                save_dir = ?5,
                temp_path = ?6,
                total_bytes = ?7,
                downloaded_bytes = ?8,
                max_connections = ?9,
                speed_limit_bps = ?10,
                etag = ?11,
                last_modified = ?12,
                headers_json = ?13,
                referer = ?14,
                resumable = ?15,
                checksum_sha256 = ?16,
                error_code = ?17,
                error_message = ?18,
                priority = ?19,
                metadata_json = ?20,
                updated_at = ?21,
                completed_at = ?22
             WHERE id = ?1",
            params![
                task.id,
                task.status.as_str(),
                task.resolved_url,
                task.filename,
                task.save_dir,
                task.temp_path,
                task.total_bytes.map(|v| v as i64),
                task.downloaded_bytes as i64,
                task.max_connections as i64,
                task.speed_limit_bps as i64,
                task.etag,
                task.last_modified,
                headers_json,
                task.referer,
                if task.resumable { 1 } else { 0 },
                task.checksum_sha256,
                task.error_code,
                task.error_message,
                task.priority,
                task.metadata_json,
                task.updated_at,
                task.completed_at,
            ],
        )?;
        Ok(())
    }

    pub fn update_task_filename(&self, task_id: &str, new_filename: &str) -> VeloceResult<()> {
        let conn = self.lock()?;
        let now = chrono::Utc::now().timestamp_millis();
        conn.execute(
            "UPDATE tasks SET filename = ?2, updated_at = ?3 WHERE id = ?1",
            params![task_id, new_filename, now],
        )?;
        Ok(())
    }

    pub fn update_task_checksum(&self, task_id: &str, sha256: &str) -> VeloceResult<()> {
        let conn = self.lock()?;
        let now = chrono::Utc::now().timestamp_millis();
        conn.execute(
            "UPDATE tasks SET checksum_sha256 = ?2, updated_at = ?3 WHERE id = ?1",
            params![task_id, sha256, now],
        )?;
        Ok(())
    }

    pub fn delete_task(&self, task_id: &str) -> VeloceResult<()> {
        let conn = self.lock()?;
        conn.execute("DELETE FROM tasks WHERE id = ?1", params![task_id])?;
        Ok(())
    }

    pub fn get_task(&self, task_id: &str) -> VeloceResult<Option<TaskRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, protocol, status, url, resolved_url, filename, save_dir, temp_path,
                    total_bytes, downloaded_bytes, max_connections, speed_limit_bps,
                    etag, last_modified, headers_json, referer, resumable, checksum_sha256,
                    error_code, error_message, priority, metadata_json, created_at, updated_at, completed_at
             FROM tasks WHERE id = ?1",
        )?;
        let res = stmt
            .query_row(params![task_id], |r| row_to_task(r, self.cipher.as_ref()))
            .optional()?;
        Ok(res)
    }

    pub fn list_tasks(&self) -> VeloceResult<Vec<TaskRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, protocol, status, url, resolved_url, filename, save_dir, temp_path,
                    total_bytes, downloaded_bytes, max_connections, speed_limit_bps,
                    etag, last_modified, headers_json, referer, resumable, checksum_sha256,
                    error_code, error_message, priority, metadata_json, created_at, updated_at, completed_at
             FROM tasks
             ORDER BY
               CASE WHEN status = 'failed' THEN 0
                    WHEN status IN ('running', 'probing', 'merging') THEN 1
                    WHEN status = 'queued' THEN 2
                    WHEN status = 'paused' THEN 3
                    ELSE 4 END,
               created_at DESC",
        )?;
        let rows = stmt.query_map([], |r| row_to_task(r, self.cipher.as_ref()))?;
        let mut tasks = Vec::new();
        for row in rows {
            tasks.push(row?);
        }
        Ok(tasks)
    }

    /// On startup, any task previously marked running/probing/merging did not shut down cleanly;
    /// transition it to paused so the user or auto-resume logic can cleanly pick it up.
    pub fn recover_interrupted_tasks(&self) -> VeloceResult<usize> {
        let conn = self.lock()?;
        let now = chrono::Utc::now().timestamp_millis();
        let count = conn.execute(
            "UPDATE tasks SET status = 'paused', updated_at = ?1
             WHERE status IN ('running', 'probing', 'merging')",
            params![now],
        )?;
        conn.execute(
            "UPDATE task_segments SET state = 'pending' WHERE state = 'active'",
            [],
        )?;
        Ok(count)
    }

    pub fn replace_segments(&self, task_id: &str, segments: &[SegmentRecord]) -> VeloceResult<()> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM task_segments WHERE task_id = ?1",
            params![task_id],
        )?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO task_segments (task_id, segment_idx, start_byte, current_byte, end_byte, state, chunk_sha256)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for seg in segments {
                stmt.execute(params![
                    task_id,
                    seg.segment_idx as i64,
                    seg.start_byte as i64,
                    seg.current_byte as i64,
                    seg.end_byte as i64,
                    seg.state.as_str(),
                    seg.chunk_sha256,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn list_segments(&self, task_id: &str) -> VeloceResult<Vec<SegmentRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT task_id, segment_idx, start_byte, current_byte, end_byte, state, chunk_sha256
             FROM task_segments WHERE task_id = ?1 ORDER BY segment_idx ASC",
        )?;
        let rows = stmt.query_map(params![task_id], |row| {
            Ok(SegmentRecord {
                task_id: row.get(0)?,
                segment_idx: row.get::<_, i64>(1)? as u32,
                start_byte: row.get::<_, i64>(2)? as u64,
                current_byte: row.get::<_, i64>(3)? as u64,
                end_byte: row.get::<_, i64>(4)? as u64,
                state: SegmentState::from_db(&row.get::<_, String>(5)?),
                chunk_sha256: row.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn list_category_rules(&self) -> VeloceResult<Vec<CategoryRule>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, name, extensions_json, directory_mode, target_dir, enabled, sort_order
             FROM category_rules ORDER BY sort_order ASC, name ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let exts_str: String = row.get(2)?;
            let extensions: Vec<String> = serde_json::from_str(&exts_str).unwrap_or_default();
            Ok(CategoryRule {
                id: row.get(0)?,
                name: row.get(1)?,
                extensions,
                directory_mode: DirectoryMode::from_db(&row.get::<_, String>(3)?),
                target_dir: row.get(4)?,
                enabled: row.get::<_, i64>(5)? != 0,
                sort_order: row.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn upsert_category_rule(&self, rule: &CategoryRule) -> VeloceResult<()> {
        let conn = self.lock()?;
        let exts_json = serde_json::to_string(&rule.extensions)?;
        conn.execute(
            "INSERT INTO category_rules (id, name, extensions_json, directory_mode, target_dir, enabled, sort_order)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               extensions_json = excluded.extensions_json,
               directory_mode = excluded.directory_mode,
               target_dir = excluded.target_dir,
               enabled = excluded.enabled,
               sort_order = excluded.sort_order",
            params![
                rule.id,
                rule.name,
                exts_json,
                rule.directory_mode.as_str(),
                rule.target_dir,
                if rule.enabled { 1 } else { 0 },
                rule.sort_order,
            ],
        )?;
        Ok(())
    }

    pub fn delete_category_rule(&self, id: &str) -> VeloceResult<()> {
        let conn = self.lock()?;
        conn.execute("DELETE FROM category_rules WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn load_preferences(&self) -> VeloceResult<Preferences> {
        let conn = self.lock()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT value_json FROM preferences WHERE key = 'app_preferences'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if self.cipher.is_none() {
            return Ok(raw.map(|json| serde_json::from_str(&json)).transpose()?.unwrap_or_else(default_preferences));
        }
        if let Some(json) = raw {
            if let Ok(mut prefs) = serde_json::from_str::<Preferences>(&json) {
                let mut changed = false;
                if prefs.api.token.trim().is_empty() {
                    prefs.api.token = crate::types::generate_api_token();
                    changed = true;
                }
                if changed {
                    drop(conn);
                    self.save_preferences(&prefs)?;
                }
                return Ok(prefs);
            }
        }
        let defaults = default_preferences();
        drop(conn);
        self.save_preferences(&defaults)?;
        Ok(defaults)
    }

    pub fn save_preferences(&self, prefs: &Preferences) -> VeloceResult<()> {
        let conn = self.lock()?;
        let json = serde_json::to_string(prefs)?;
        let now = chrono::Utc::now().timestamp_millis();
        conn.execute(
            "INSERT INTO preferences (key, value_json, updated_at)
             VALUES ('app_preferences', ?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
            params![json, now],
        )?;
        Ok(())
    }

    pub fn list_speed_schedules(&self) -> VeloceResult<Vec<SpeedSchedule>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, name, days_mask, start_minute, end_minute, download_bps, enabled
             FROM speed_schedules ORDER BY start_minute ASC, name ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(SpeedSchedule {
                id: row.get(0)?,
                name: row.get(1)?,
                days_mask: row.get::<_, i64>(2)?.clamp(0, 127) as u8,
                start_minute: row.get::<_, i64>(3)?.clamp(0, 1439) as u16,
                end_minute: row.get::<_, i64>(4)?.clamp(0, 1439) as u16,
                download_bps: row.get::<_, i64>(5)?.max(0) as u64,
                enabled: row.get::<_, i64>(6)? != 0,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn upsert_speed_schedule(&self, schedule: &SpeedSchedule) -> VeloceResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO speed_schedules (id, name, days_mask, start_minute, end_minute, download_bps, enabled)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               days_mask = excluded.days_mask,
               start_minute = excluded.start_minute,
               end_minute = excluded.end_minute,
               download_bps = excluded.download_bps,
               enabled = excluded.enabled",
            params![
                schedule.id,
                schedule.name,
                i64::from(schedule.days_mask),
                i64::from(schedule.start_minute.min(1439)),
                i64::from(schedule.end_minute.min(1439)),
                schedule.download_bps as i64,
                if schedule.enabled { 1 } else { 0 },
            ],
        )?;
        Ok(())
    }

    pub fn delete_speed_schedule(&self, id: &str) -> VeloceResult<()> {
        let conn = self.lock()?;
        conn.execute("DELETE FROM speed_schedules WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn check_integrity(&self, db_path: &Path) -> VeloceResult<DbIntegrityReport> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare("PRAGMA integrity_check")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut messages = Vec::new();
        for item in rows {
            messages.push(item?);
        }
        let ok = messages.len() == 1 && messages[0].eq_ignore_ascii_case("ok");
        let task_count: i64 =
            conn.query_row("SELECT COUNT(*) FROM tasks", [], |r| r.get(0))?;
        let segment_count: i64 =
            conn.query_row("SELECT COUNT(*) FROM task_segments", [], |r| r.get(0))?;
        let db_size_bytes = std::fs::metadata(db_path).map(|m| m.len()).unwrap_or(0);

        Ok(DbIntegrityReport {
            ok,
            messages,
            db_size_bytes,
            task_count: task_count.max(0) as usize,
            segment_count: segment_count.max(0) as usize,
        })
    }

    // -----------------------------------------------------------------------
    // Vault Account CRUD
    // -----------------------------------------------------------------------

    pub fn list_vault_account_rows(&self) -> VeloceResult<Vec<VaultAccountRow>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, site_key, display_name, domain, auth_type, is_primary,
                    encrypted_secret_b64, nonce_b64, created_at, updated_at
             FROM vault_accounts
             ORDER BY site_key ASC, is_primary DESC, updated_at DESC",
        )?;
        let rows = stmt.query_map([], row_to_vault_account)?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn get_vault_account_row(&self, id: &str) -> VeloceResult<Option<VaultAccountRow>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, site_key, display_name, domain, auth_type, is_primary,
                    encrypted_secret_b64, nonce_b64, created_at, updated_at
             FROM vault_accounts WHERE id = ?1",
        )?;
        Ok(stmt.query_row(params![id], row_to_vault_account).optional()?)
    }

    pub fn get_primary_vault_account_row(
        &self,
        site_key: &str,
    ) -> VeloceResult<Option<VaultAccountRow>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, site_key, display_name, domain, auth_type, is_primary,
                    encrypted_secret_b64, nonce_b64, created_at, updated_at
             FROM vault_accounts
             WHERE lower(site_key) = lower(?1)
             ORDER BY is_primary DESC, updated_at DESC
             LIMIT 1",
        )?;
        Ok(stmt
            .query_row(params![site_key], row_to_vault_account)
            .optional()?)
    }

    pub fn upsert_vault_account_row(&self, row: &VaultAccountRow) -> VeloceResult<()> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        if row.is_primary {
            tx.execute(
                "UPDATE vault_accounts SET is_primary = 0 WHERE lower(site_key) = lower(?1) AND id != ?2",
                params![row.site_key, row.id],
            )?;
        }
        tx.execute(
            "INSERT INTO vault_accounts (
                id, site_key, display_name, domain, auth_type, is_primary,
                encrypted_secret_b64, nonce_b64, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET
                site_key = excluded.site_key,
                display_name = excluded.display_name,
                domain = excluded.domain,
                auth_type = excluded.auth_type,
                is_primary = excluded.is_primary,
                encrypted_secret_b64 = excluded.encrypted_secret_b64,
                nonce_b64 = excluded.nonce_b64,
                updated_at = excluded.updated_at",
            params![
                row.id,
                row.site_key,
                row.display_name,
                row.domain,
                row.auth_type,
                if row.is_primary { 1 } else { 0 },
                row.encrypted_secret_b64,
                row.nonce_b64,
                row.created_at,
                row.updated_at,
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn delete_vault_account(&self, id: &str) -> VeloceResult<()> {
        let conn = self.lock()?;
        conn.execute("DELETE FROM vault_accounts WHERE id = ?1", params![id])?;
        Ok(())
    }

    // -----------------------------------------------------------------------
    // JS Extension CRUD & Scoped Storage
    // -----------------------------------------------------------------------

    pub fn list_extensions(&self) -> VeloceResult<Vec<InstalledExtension>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT manifest_json, install_dir, enabled, installed_at, updated_at
             FROM extensions ORDER BY installed_at ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let manifest_str: String = row.get(0)?;
            let manifest = serde_json::from_str(&manifest_str).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?;
            Ok(InstalledExtension {
                manifest,
                install_dir: row.get(1)?,
                enabled: row.get::<_, i64>(2)? != 0,
                installed_at: row.get(3)?,
                updated_at: row.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn get_extension(&self, id: &str) -> VeloceResult<Option<InstalledExtension>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT manifest_json, install_dir, enabled, installed_at, updated_at
             FROM extensions WHERE id = ?1",
        )?;
        let res = stmt
            .query_row(params![id], |row| {
                let manifest_str: String = row.get(0)?;
                let manifest = serde_json::from_str(&manifest_str).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(
                        0,
                        rusqlite::types::Type::Text,
                        Box::new(e),
                    )
                })?;
                Ok(InstalledExtension {
                    manifest,
                    install_dir: row.get(1)?,
                    enabled: row.get::<_, i64>(2)? != 0,
                    installed_at: row.get(3)?,
                    updated_at: row.get(4)?,
                })
            })
            .optional()?;
        Ok(res)
    }

    pub fn upsert_extension(&self, ext: &InstalledExtension) -> VeloceResult<()> {
        let conn = self.lock()?;
        let manifest_json = serde_json::to_string(&ext.manifest)?;
        conn.execute(
            "INSERT INTO extensions (id, manifest_json, install_dir, enabled, installed_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                manifest_json = excluded.manifest_json,
                install_dir = excluded.install_dir,
                enabled = excluded.enabled,
                updated_at = excluded.updated_at",
            params![
                ext.manifest.id,
                manifest_json,
                ext.install_dir,
                if ext.enabled { 1 } else { 0 },
                ext.installed_at,
                ext.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn set_extension_enabled(&self, id: &str, enabled: bool) -> VeloceResult<()> {
        let conn = self.lock()?;
        let now = chrono::Utc::now().timestamp_millis();
        conn.execute(
            "UPDATE extensions SET enabled = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, if enabled { 1 } else { 0 }, now],
        )?;
        Ok(())
    }

    pub fn delete_extension(&self, id: &str) -> VeloceResult<()> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM extension_storage WHERE extension_id = ?1",
            params![id],
        )?;
        tx.execute("DELETE FROM extensions WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn ext_storage_get(&self, extension_id: &str, key: &str) -> VeloceResult<Option<String>> {
        let conn = self.lock()?;
        let val = conn
            .query_row(
                "SELECT value_json FROM extension_storage WHERE extension_id = ?1 AND storage_key = ?2",
                params![extension_id, key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(val)
    }

    pub fn ext_storage_set(
        &self,
        extension_id: &str,
        key: &str,
        value_json: &str,
    ) -> VeloceResult<()> {
        let conn = self.lock()?;
        let now = chrono::Utc::now().timestamp_millis();
        conn.execute(
            "INSERT INTO extension_storage (extension_id, storage_key, value_json, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(extension_id, storage_key) DO UPDATE SET
                value_json = excluded.value_json,
                updated_at = excluded.updated_at",
            params![extension_id, key, value_json, now],
        )?;
        Ok(())
    }
}

fn ensure_tasks_metadata_column(conn: &Connection) -> VeloceResult<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(tasks)")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(1))?;
    let mut has_col = false;
    for col in rows {
        if col?.eq_ignore_ascii_case("metadata_json") {
            has_col = true;
            break;
        }
    }
    if !has_col {
        conn.execute("ALTER TABLE tasks ADD COLUMN metadata_json TEXT", [])?;
    }
    Ok(())
}

fn row_to_vault_account(row: &rusqlite::Row<'_>) -> rusqlite::Result<VaultAccountRow> {
    Ok(VaultAccountRow {
        id: row.get(0)?,
        site_key: row.get(1)?,
        display_name: row.get(2)?,
        domain: row.get(3)?,
        auth_type: row.get(4)?,
        is_primary: row.get::<_, i64>(5)? != 0,
        encrypted_secret_b64: row.get(6)?,
        nonce_b64: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    })
}

fn row_to_task(row: &rusqlite::Row<'_>, cipher: Option<&crate::vault::HeaderCipher>) -> rusqlite::Result<TaskRecord> {
    let headers_str: String = row.get(14)?;
    let headers = match cipher {
        Some(cipher) if headers_str != "{}" => {
            let json = cipher.unseal(&row.get::<_, String>(0)?, &headers_str)
                .and_then(|s| Ok(serde_json::from_str(&s)?));
            json.map_err(|err| rusqlite::Error::FromSqlConversionFailure(
                14, rusqlite::types::Type::Text, Box::new(err)
            ))?
        }
        _ => HashMap::new(),
    };
    Ok(TaskRecord {
        id: row.get(0)?,
        protocol: TaskProtocol::from_db(&row.get::<_, String>(1)?),
        status: TaskStatus::from_db(&row.get::<_, String>(2)?),
        url: row.get(3)?,
        resolved_url: row.get(4)?,
        filename: row.get(5)?,
        save_dir: row.get(6)?,
        temp_path: row.get(7)?,
        total_bytes: row.get::<_, Option<i64>>(8)?.map(|v| v.max(0) as u64),
        downloaded_bytes: row.get::<_, i64>(9)?.max(0) as u64,
        max_connections: row.get::<_, i64>(10)?.max(1) as u32,
        speed_limit_bps: row.get::<_, i64>(11)?.max(0) as u64,
        etag: row.get(12)?,
        last_modified: row.get(13)?,
        headers,
        referer: row.get(15)?,
        resumable: row.get::<_, i64>(16)? != 0,
        checksum_sha256: row.get(17)?,
        error_code: row.get(18)?,
        error_message: row.get(19)?,
        priority: row.get(20)?,
        metadata_json: row.get(21)?,
        created_at: row.get(22)?,
        updated_at: row.get(23)?,
        completed_at: row.get(24)?,
    })
}
