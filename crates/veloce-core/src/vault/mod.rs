use crate::db::Database;
use crate::error::{VeloceError, VeloceResult};
use crate::types::{SaveVaultAccountRequest, VaultAccountRow, VaultAccountSummary, VaultSecret};
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use pbkdf2::pbkdf2_hmac;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

const PBKDF2_ITERATIONS: u32 = 100_000;
const BACKUP_FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupAccountPayload {
    id: String,
    site_key: String,
    display_name: String,
    domain: String,
    auth_type: String,
    is_primary: bool,
    secret: VaultSecret,
    created_at: i64,
    updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VaultBackupEnvelope {
    format: String,
    version: u32,
    kdf: String,
    iterations: u32,
    salt_b64: String,
    nonce_b64: String,
    ciphertext_b64: String,
    exported_at: i64,
}

pub struct CredentialVault {
    db: Arc<Database>,
    master_key: [u8; 32],
    #[allow(dead_code)]
    key_path: PathBuf,
}

impl CredentialVault {
    pub fn open(db: Arc<Database>, data_dir: &Path) -> VeloceResult<Self> {
        let key_path = data_dir.join("vault.key");
        let master_key = load_or_create_master_key(&key_path)?;
        Ok(Self {
            db,
            master_key,
            key_path,
        })
    }

    pub fn list_accounts(&self) -> VeloceResult<Vec<VaultAccountSummary>> {
        let rows = self.db.list_vault_account_rows()?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let (has_cookies, has_token, header_count) = match self.decrypt_secret(&row) {
                Ok(secret) => (
                    secret.cookies.as_deref().is_some_and(|s| !s.trim().is_empty()),
                    secret.token.as_deref().is_some_and(|s| !s.trim().is_empty()),
                    secret.extra_headers.len(),
                ),
                Err(_) => (false, false, 0),
            };
            out.push(VaultAccountSummary {
                id: row.id,
                site_key: row.site_key,
                display_name: row.display_name,
                domain: row.domain,
                auth_type: row.auth_type,
                is_primary: row.is_primary,
                has_cookies,
                has_token,
                header_count,
                created_at: row.created_at,
                updated_at: row.updated_at,
            });
        }
        Ok(out)
    }

    pub fn save_account(&self, req: SaveVaultAccountRequest) -> VeloceResult<VaultAccountSummary> {
        let site_key = req.site_key.trim().to_lowercase();
        if site_key.is_empty() {
            return Err(VeloceError::InvalidInput("站点标识不能为空".into()));
        }
        let domain = req.domain.trim().to_lowercase();
        let display_name = if req.display_name.trim().is_empty() {
            site_key.clone()
        } else {
            req.display_name.trim().to_string()
        };
        let auth_type = if req.auth_type.trim().is_empty() {
            "cookie".to_string()
        } else {
            req.auth_type.trim().to_lowercase()
        };

        let now = chrono::Utc::now().timestamp_millis();
        let id = req
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| Uuid::new_v4().to_string());

        let existing_created = self
            .db
            .get_vault_account_row(&id)?
            .map_or(now, |r| r.created_at);

        let (encrypted_secret_b64, nonce_b64) = self.encrypt_secret(&req.secret)?;
        let row = VaultAccountRow {
            id: id.clone(),
            site_key: site_key.clone(),
            display_name: display_name.clone(),
            domain: domain.clone(),
            auth_type: auth_type.clone(),
            is_primary: req.is_primary,
            encrypted_secret_b64,
            nonce_b64,
            created_at: existing_created,
            updated_at: now,
        };
        self.db.upsert_vault_account_row(&row)?;

        Ok(VaultAccountSummary {
            id,
            site_key,
            display_name,
            domain,
            auth_type,
            is_primary: req.is_primary,
            has_cookies: req
                .secret
                .cookies
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            has_token: req
                .secret
                .token
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            header_count: req.secret.extra_headers.len(),
            created_at: existing_created,
            updated_at: now,
        })
    }

    pub fn get_primary_secret(&self, site_key: &str) -> VeloceResult<Option<VaultSecret>> {
        let Some(row) = self.db.get_primary_vault_account_row(site_key)? else {
            return Ok(None);
        };
        Ok(Some(self.decrypt_secret(&row)?))
    }

    pub fn get_account_secret(&self, id: &str) -> VeloceResult<Option<VaultSecret>> {
        let Some(row) = self.db.get_vault_account_row(id)? else {
            return Ok(None);
        };
        Ok(Some(self.decrypt_secret(&row)?))
    }

    pub fn delete_account(&self, id: &str) -> VeloceResult<()> {
        self.db.delete_vault_account(id)
    }

    pub fn export_encrypted_backup(&self, password: &str, out_path: &Path) -> VeloceResult<String> {
        if password.len() < 4 {
            return Err(VeloceError::InvalidInput("备份口令至少需要 4 个字符".into()));
        }
        let rows = self.db.list_vault_account_rows()?;
        let mut payload = Vec::with_capacity(rows.len());
        for row in rows {
            let secret = self.decrypt_secret(&row)?;
            payload.push(BackupAccountPayload {
                id: row.id,
                site_key: row.site_key,
                display_name: row.display_name,
                domain: row.domain,
                auth_type: row.auth_type,
                is_primary: row.is_primary,
                secret,
                created_at: row.created_at,
                updated_at: row.updated_at,
            });
        }
        let plaintext = serde_json::to_vec(&payload)?;

        let salt = random_16_bytes();
        let nonce_bytes = random_12_bytes();
        let mut derived = [0u8; 32];
        pbkdf2_hmac::<Sha256>(password.as_bytes(), &salt, PBKDF2_ITERATIONS, &mut derived);

        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&derived));
        let ciphertext = cipher
            .encrypt(Nonce::from_slice(&nonce_bytes), plaintext.as_ref())
            .map_err(|_| VeloceError::Internal("凭据备份加密失败".into()))?;

        let envelope = VaultBackupEnvelope {
            format: "veloce-vault".to_string(),
            version: BACKUP_FORMAT_VERSION,
            kdf: "PBKDF2-HMAC-SHA256".to_string(),
            iterations: PBKDF2_ITERATIONS,
            salt_b64: BASE64.encode(salt),
            nonce_b64: BASE64.encode(nonce_bytes),
            ciphertext_b64: BASE64.encode(ciphertext),
            exported_at: chrono::Utc::now().timestamp_millis(),
        };

        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let json = serde_json::to_string_pretty(&envelope)?;
        std::fs::write(out_path, json)?;
        Ok(out_path.to_string_lossy().to_string())
    }

    pub fn import_encrypted_backup(&self, password: &str, backup_path: &Path) -> VeloceResult<usize> {
        let raw = std::fs::read_to_string(backup_path)?;
        let envelope: VaultBackupEnvelope = serde_json::from_str(&raw)
            .map_err(|e| VeloceError::InvalidInput(format!("无效的备份文件格式: {e}")))?;

        if envelope.format != "veloce-vault" || envelope.version != BACKUP_FORMAT_VERSION {
            return Err(VeloceError::InvalidInput("不支持的凭据备份版本".into()));
        }

        let salt = BASE64
            .decode(envelope.salt_b64.trim())
            .map_err(|_| VeloceError::InvalidInput("备份盐值解码失败".into()))?;
        let nonce_bytes = BASE64
            .decode(envelope.nonce_b64.trim())
            .map_err(|_| VeloceError::InvalidInput("备份 nonce 解码失败".into()))?;
        let ciphertext = BASE64
            .decode(envelope.ciphertext_b64.trim())
            .map_err(|_| VeloceError::InvalidInput("备份密文解码失败".into()))?;

        if nonce_bytes.len() != 12 {
            return Err(VeloceError::InvalidInput("备份 nonce 长度无效".into()));
        }

        let mut derived = [0u8; 32];
        pbkdf2_hmac::<Sha256>(
            password.as_bytes(),
            &salt,
            envelope.iterations.max(10_000),
            &mut derived,
        );

        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&derived));
        let plaintext = cipher
            .decrypt(Nonce::from_slice(&nonce_bytes), ciphertext.as_ref())
            .map_err(|_| VeloceError::InvalidInput("备份口令错误或文件已损坏".into()))?;

        let items: Vec<BackupAccountPayload> = serde_json::from_slice(&plaintext)
            .map_err(|e| VeloceError::InvalidInput(format!("备份内容解析失败: {e}")))?;

        let mut imported = 0usize;
        for item in items {
            let (encrypted_secret_b64, nonce_b64) = self.encrypt_secret(&item.secret)?;
            let row = VaultAccountRow {
                id: item.id,
                site_key: item.site_key,
                display_name: item.display_name,
                domain: item.domain,
                auth_type: item.auth_type,
                is_primary: item.is_primary,
                encrypted_secret_b64,
                nonce_b64,
                created_at: item.created_at,
                updated_at: item.updated_at,
            };
            self.db.upsert_vault_account_row(&row)?;
            imported += 1;
        }
        Ok(imported)
    }

    fn encrypt_secret(&self, secret: &VaultSecret) -> VeloceResult<(String, String)> {
        let plaintext = serde_json::to_vec(secret)?;
        let nonce_bytes = random_12_bytes();
        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&self.master_key));
        let ciphertext = cipher
            .encrypt(Nonce::from_slice(&nonce_bytes), plaintext.as_ref())
            .map_err(|_| VeloceError::Internal("凭据加密失败".into()))?;
        Ok((BASE64.encode(ciphertext), BASE64.encode(nonce_bytes)))
    }

    fn decrypt_secret(&self, row: &VaultAccountRow) -> VeloceResult<VaultSecret> {
        let ciphertext = BASE64
            .decode(row.encrypted_secret_b64.trim())
            .map_err(|_| VeloceError::Internal("凭据密文损坏".into()))?;
        let nonce_bytes = BASE64
            .decode(row.nonce_b64.trim())
            .map_err(|_| VeloceError::Internal("凭据 nonce 损坏".into()))?;
        if nonce_bytes.len() != 12 {
            return Err(VeloceError::Internal("凭据 nonce 长度无效".into()));
        }
        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&self.master_key));
        let plaintext = cipher
            .decrypt(Nonce::from_slice(&nonce_bytes), ciphertext.as_ref())
            .map_err(|_| VeloceError::Internal("凭据解密失败（主密钥不匹配）".into()))?;
        let secret: VaultSecret = serde_json::from_slice(&plaintext)?;
        Ok(secret)
    }
}

// Task headers share the local vault key. Bind each envelope to its task and purpose.
pub(crate) struct HeaderCipher(Aes256Gcm);

impl HeaderCipher {
    pub(crate) fn open(dir: &Path) -> VeloceResult<Self> {
        let key = load_or_create_master_key(&dir.join("vault.key"))?;
        Ok(Self(Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&key))))
    }

    pub(crate) fn seal(&self, id: &str, json: &str) -> VeloceResult<String> {
        use aes_gcm::aead::{AeadCore, OsRng, Payload};
        if json == "{}" {
            return Ok(json.to_owned());
        }
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
        let aad = format!("veloce:headers:v1:{id}");
        let bytes = self.0.encrypt(&nonce, Payload { msg: json.as_bytes(), aad: aad.as_bytes() })
            .map_err(|_| VeloceError::Internal("任务请求头加密失败".into()))?;
        Ok(format!("enc:v1:{}:{}", BASE64.encode(nonce), BASE64.encode(bytes)))
    }

    pub(crate) fn unseal(&self, id: &str, envelope: &str) -> VeloceResult<String> {
        use aes_gcm::aead::Payload;
        let invalid = || VeloceError::IntegrityFailed("任务请求头解密失败，请检查 vault.key".into());
        let (nonce, body) = envelope.strip_prefix("enc:v1:")
            .and_then(|s| s.split_once(':')).ok_or_else(invalid)?;
        let nonce = BASE64.decode(nonce).map_err(|_| invalid())?;
        if nonce.len() != 12 { return Err(invalid()); }
        let body = BASE64.decode(body).map_err(|_| invalid())?;
        let aad = format!("veloce:headers:v1:{id}");
        let bytes = self.0.decrypt(Nonce::from_slice(&nonce), Payload {
            msg: &body, aad: aad.as_bytes()
        }).map_err(|_| invalid())?;
        String::from_utf8(bytes).map_err(|_| invalid())
    }
}

fn load_or_create_master_key(path: &Path) -> VeloceResult<[u8; 32]> {
    if path.exists() {
        let raw = std::fs::read_to_string(path)?;
        let decoded = BASE64
            .decode(raw.trim())
            .map_err(|_| VeloceError::Internal("vault.key 解码失败".into()))?;
        if decoded.len() == 32 {
            let mut key = [0u8; 32];
            key.copy_from_slice(&decoded);
            return Ok(key);
        }
        return Err(VeloceError::Internal("vault.key 长度无效".into()));
    }

    let mut key = [0u8; 32];
    let u1 = Uuid::new_v4();
    let u2 = Uuid::new_v4();
    key[..16].copy_from_slice(u1.as_bytes());
    key[16..].copy_from_slice(u2.as_bytes());

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, BASE64.encode(key))?;
    Ok(key)
}

fn random_16_bytes() -> [u8; 16] {
    *Uuid::new_v4().as_bytes()
}

fn random_12_bytes() -> [u8; 12] {
    let b = Uuid::new_v4();
    let mut out = [0u8; 12];
    out.copy_from_slice(&b.as_bytes()[..12]);
    out
}
