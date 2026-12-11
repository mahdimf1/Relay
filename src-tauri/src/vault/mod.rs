use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use argon2::{
    password_hash::{PasswordHasher, SaltString},
    Argon2, PasswordHash, PasswordVerifier,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use chrono::{DateTime, Utc};
use parking_lot::RwLock;
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;

use crate::error::{AppError, AppResult};

const VAULT_FILE: &str = "vault.relay";
const META_FILE: &str = "vault.meta.json";
const NONCE_LEN: usize = 12;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum Protocol {
    #[default]
    Ssh,
    Telnet,
    Rdp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Host {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub auth: AuthMethod,
    #[serde(default)]
    pub protocol: Protocol,
    #[serde(default)]
    pub domain: Option<String>,
    pub group: Option<String>,
    pub tags: Vec<String>,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AuthMethod {
    Password { password: String },
    PrivateKey {
        #[serde(rename = "privateKey")]
        private_key: String,
        passphrase: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct VaultData {
    pub hosts: Vec<Host>,
    pub google: Option<GoogleTokens>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: Option<i64>,
    pub client_id: String,
    pub client_secret: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct VaultMeta {
    salt: String,
    verifier: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct EncryptedBlob {
    nonce: String,
    ciphertext: String,
}

pub struct Vault {
    inner: RwLock<VaultState>,
}

struct VaultState {
    unlocked: bool,
    key: Option<[u8; 32]>,
    data: VaultData,
    path: PathBuf,
    meta_path: PathBuf,
}

impl Vault {
    pub fn new() -> AppResult<Self> {
        let dir = app_data_dir()?;
        std::fs::create_dir_all(&dir)?;
        Ok(Self {
            inner: RwLock::new(VaultState {
                unlocked: false,
                key: None,
                data: VaultData::default(),
                path: dir.join(VAULT_FILE),
                meta_path: dir.join(META_FILE),
            }),
        })
    }

    pub fn is_initialized(&self) -> bool {
        let s = self.inner.read();
        s.meta_path.exists() && s.path.exists()
    }

    pub fn is_unlocked(&self) -> bool {
        self.inner.read().unlocked
    }

    pub fn initialize(&self, passphrase: &str) -> AppResult<()> {
        let mut s = self.inner.write();
        if s.meta_path.exists() {
            return Err(AppError::msg("vault already initialized"));
        }
        let salt = SaltString::generate(&mut OsRng);
        let argon = Argon2::default();
        let hash = argon
            .hash_password(passphrase.as_bytes(), &salt)
            .map_err(|e| AppError::msg(e.to_string()))?
            .to_string();
        let key = derive_key(passphrase, salt.as_str())?;
        let meta = VaultMeta {
            salt: salt.as_str().to_string(),
            verifier: hash,
        };
        std::fs::write(&s.meta_path, serde_json::to_vec_pretty(&meta)?)?;
        s.key = Some(key);
        s.data = VaultData::default();
        s.unlocked = true;
        persist_locked(&s)?;
        Ok(())
    }

    pub fn unlock(&self, passphrase: &str) -> AppResult<()> {
        let mut s = self.inner.write();
        let meta_bytes = std::fs::read(&s.meta_path).map_err(|_| AppError::VaultNotFound)?;
        let meta: VaultMeta = serde_json::from_slice(&meta_bytes)?;
        let parsed = PasswordHash::new(&meta.verifier)
            .map_err(|_| AppError::InvalidPassphrase)?;
        Argon2::default()
            .verify_password(passphrase.as_bytes(), &parsed)
            .map_err(|_| AppError::InvalidPassphrase)?;
        let key = derive_key(passphrase, &meta.salt)?;
        let blob_bytes = std::fs::read(&s.path)?;
        let blob: EncryptedBlob = serde_json::from_slice(&blob_bytes)?;
        let plain = decrypt(&key, &blob)?;
        s.data = serde_json::from_slice(&plain)?;
        s.key = Some(key);
        s.unlocked = true;
        Ok(())
    }

    pub fn lock(&self) {
        let mut s = self.inner.write();
        s.unlocked = false;
        s.key = None;
        s.data = VaultData::default();
    }

    pub fn list_hosts(&self) -> AppResult<Vec<Host>> {
        let s = self.inner.read();
        require_unlocked(&s)?;
        Ok(s.data.hosts.clone())
    }

    pub fn upsert_host(&self, mut host: Host) -> AppResult<Host> {
        let mut s = self.inner.write();
        require_unlocked(&s)?;
        let now = Utc::now();
        if host.id.is_empty() {
            host.id = Uuid::new_v4().to_string();
            host.created_at = now;
        }
        host.updated_at = now;
        if let Some(existing) = s.data.hosts.iter_mut().find(|h| h.id == host.id) {
            *existing = host.clone();
        } else {
            s.data.hosts.push(host.clone());
        }
        persist_locked(&s)?;
        Ok(host)
    }

    pub fn delete_host(&self, id: &str) -> AppResult<()> {
        let mut s = self.inner.write();
        require_unlocked(&s)?;
        s.data.hosts.retain(|h| h.id != id);
        persist_locked(&s)?;
        Ok(())
    }

    pub fn get_host(&self, id: &str) -> AppResult<Host> {
        let s = self.inner.read();
        require_unlocked(&s)?;
        s.data
            .hosts
            .iter()
            .find(|h| h.id == id)
            .cloned()
            .ok_or_else(|| AppError::msg("host not found"))
    }

    pub fn encrypted_bytes(&self) -> AppResult<Vec<u8>> {
        let s = self.inner.read();
        require_unlocked(&s)?;
        std::fs::read(&s.path).map_err(Into::into)
    }

    pub fn restore_encrypted(&self, bytes: &[u8], passphrase: &str) -> AppResult<()> {
        // Replace vault file, keep current meta if passphrase matches after restore attempt
        let mut s = self.inner.write();
        let meta_bytes = std::fs::read(&s.meta_path).map_err(|_| AppError::VaultNotFound)?;
        let meta: VaultMeta = serde_json::from_slice(&meta_bytes)?;
        let parsed = PasswordHash::new(&meta.verifier)
            .map_err(|_| AppError::InvalidPassphrase)?;
        Argon2::default()
            .verify_password(passphrase.as_bytes(), &parsed)
            .map_err(|_| AppError::InvalidPassphrase)?;
        let key = derive_key(passphrase, &meta.salt)?;
        let blob: EncryptedBlob = serde_json::from_slice(bytes)
            .map_err(|_| AppError::msg("invalid backup blob"))?;
        let plain = decrypt(&key, &blob)?;
        let data: VaultData = serde_json::from_slice(&plain)?;
        std::fs::write(&s.path, bytes)?;
        s.key = Some(key);
        s.data = data;
        s.unlocked = true;
        Ok(())
    }

    pub fn set_google_tokens(&self, tokens: Option<GoogleTokens>) -> AppResult<()> {
        let mut s = self.inner.write();
        require_unlocked(&s)?;
        s.data.google = tokens;
        persist_locked(&s)?;
        Ok(())
    }

    pub fn google_tokens(&self) -> AppResult<Option<GoogleTokens>> {
        let s = self.inner.read();
        require_unlocked(&s)?;
        Ok(s.data.google.clone())
    }

    pub fn export_plaintext_json(&self) -> AppResult<String> {
        let s = self.inner.read();
        require_unlocked(&s)?;
        // Redact secrets for display? For backup we use encrypted_bytes.
        // This is for debugging only — keep hosts without exposing password in UI via separate DTO.
        Ok(serde_json::to_string_pretty(&s.data.hosts)?)
    }
}

fn require_unlocked(s: &VaultState) -> AppResult<()> {
    if s.unlocked && s.key.is_some() {
        Ok(())
    } else {
        Err(AppError::VaultLocked)
    }
}

fn persist_locked(s: &VaultState) -> AppResult<()> {
    let key = s.key.ok_or(AppError::VaultLocked)?;
    let plain = serde_json::to_vec(&s.data)?;
    let blob = encrypt(&key, &plain)?;
    std::fs::write(&s.path, serde_json::to_vec_pretty(&blob)?)?;
    Ok(())
}

fn derive_key(passphrase: &str, salt: &str) -> AppResult<[u8; 32]> {
    let mut key = [0u8; 32];
    Argon2::default()
        .hash_password_into(passphrase.as_bytes(), salt.as_bytes(), &mut key)
        .map_err(|e| AppError::msg(e.to_string()))?;
    Ok(key)
}

fn encrypt(key: &[u8; 32], plaintext: &[u8]) -> AppResult<EncryptedBlob> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| AppError::msg(e.to_string()))?;
    let mut nonce_bytes = [0u8; NONCE_LEN];
    rand::RngCore::fill_bytes(&mut OsRng, &mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, plaintext)
        .map_err(|e| AppError::msg(e.to_string()))?;
    Ok(EncryptedBlob {
        nonce: B64.encode(nonce_bytes),
        ciphertext: B64.encode(ciphertext),
    })
}

fn decrypt(key: &[u8; 32], blob: &EncryptedBlob) -> AppResult<Vec<u8>> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| AppError::msg(e.to_string()))?;
    let nonce_bytes = B64
        .decode(&blob.nonce)
        .map_err(|e| AppError::msg(e.to_string()))?;
    let ciphertext = B64
        .decode(&blob.ciphertext)
        .map_err(|e| AppError::msg(e.to_string()))?;
    let nonce = Nonce::from_slice(&nonce_bytes);
    cipher
        .decrypt(nonce, ciphertext.as_ref())
        .map_err(|_| AppError::InvalidPassphrase)
}

pub fn app_data_dir() -> AppResult<PathBuf> {
    let base = dirs::data_dir().ok_or_else(|| AppError::msg("no data dir"))?;
    Ok(base.join("relay"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_encrypt() {
        let key = [7u8; 32];
        let blob = encrypt(&key, b"hello vault").unwrap();
        let plain = decrypt(&key, &blob).unwrap();
        assert_eq!(plain, b"hello vault");
    }
}
