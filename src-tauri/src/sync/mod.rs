use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::error::{AppError, AppResult};
use crate::vault::{GoogleTokens, Vault};

const DRIVE_FILE_NAME: &str = "relay-vault.backup";
const REDIRECT_PORT: u16 = 17843;
const SCOPES: &str = "https://www.googleapis.com/auth/drive.file";

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleAuthConfig {
    pub client_id: String,
    pub client_secret: String,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
}

#[derive(Deserialize)]
struct DriveFileList {
    files: Option<Vec<DriveFile>>,
}

#[derive(Deserialize)]
struct DriveFile {
    id: String,
    #[allow(dead_code)]
    name: String,
}

pub fn auth_url(cfg: &GoogleAuthConfig) -> String {
    let redirect = format!("http://127.0.0.1:{REDIRECT_PORT}/callback");
    format!(
        "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope={}&access_type=offline&prompt=consent",
        urlencoding::encode(&cfg.client_id),
        urlencoding::encode(&redirect),
        urlencoding::encode(SCOPES),
    )
}

pub async fn complete_oauth(
    vault: &Vault,
    cfg: GoogleAuthConfig,
) -> AppResult<GoogleTokens> {
    let code = listen_for_code().await?;
    let redirect = format!("http://127.0.0.1:{REDIRECT_PORT}/callback");
    let client = reqwest::Client::new();
    let resp = client
        .post("https://oauth2.googleapis.com/token")
        .form(&[
            ("code", code.as_str()),
            ("client_id", cfg.client_id.as_str()),
            ("client_secret", cfg.client_secret.as_str()),
            ("redirect_uri", redirect.as_str()),
            ("grant_type", "authorization_code"),
        ])
        .send()
        .await
        .map_err(|e| AppError::msg(format!("token request: {e}")))?
        .error_for_status()
        .map_err(|e| AppError::msg(format!("token status: {e}")))?
        .json::<TokenResponse>()
        .await
        .map_err(|e| AppError::msg(format!("token parse: {e}")))?;

    let expires_at = resp
        .expires_in
        .map(|s| chrono::Utc::now().timestamp() + s);

    let tokens = GoogleTokens {
        access_token: resp.access_token,
        refresh_token: resp.refresh_token,
        expires_at,
        client_id: cfg.client_id,
        client_secret: cfg.client_secret,
    };
    vault.set_google_tokens(Some(tokens.clone()))?;
    Ok(tokens)
}

async fn listen_for_code() -> AppResult<String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], REDIRECT_PORT));
    let listener = TcpListener::bind(addr)
        .await
        .map_err(|e| AppError::msg(format!("bind oauth port: {e}")))?;

    let (mut socket, _) = listener
        .accept()
        .await
        .map_err(|e| AppError::msg(format!("oauth accept: {e}")))?;

    let mut buf = vec![0u8; 4096];
    let n = socket
        .read(&mut buf)
        .await
        .map_err(|e| AppError::msg(format!("oauth read: {e}")))?;
    let req = String::from_utf8_lossy(&buf[..n]);
    let code = extract_code(&req).ok_or_else(|| AppError::msg("no code in redirect"))?;

    let body = "<html><body style='font-family:sans-serif;background:#0e1116;color:#e8ecef;display:flex;align-items:center;justify-content:center;height:100vh'><div><h1>Relay</h1><p>Google linked. You can close this tab.</p></div></body></html>";
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = socket.write_all(resp.as_bytes()).await;
    Ok(code)
}

fn extract_code(req: &str) -> Option<String> {
    let line = req.lines().next()?;
    let path = line.split_whitespace().nth(1)?;
    let q = path.split('?').nth(1)?;
    for pair in q.split('&') {
        let mut it = pair.splitn(2, '=');
        let k = it.next()?;
        let v = it.next().unwrap_or("");
        if k == "code" {
            return Some(urlencoding::decode(v).ok()?.into_owned());
        }
    }
    None
}

async fn ensure_access_token(vault: &Vault) -> AppResult<String> {
    let mut tokens = vault
        .google_tokens()?
        .ok_or_else(|| AppError::msg("Google not linked"))?;

    let now = chrono::Utc::now().timestamp();
    let expired = tokens
        .expires_at
        .map(|t| t < now + 60)
        .unwrap_or(false);

    if expired {
        let refresh = tokens
            .refresh_token
            .clone()
            .ok_or_else(|| AppError::msg("no refresh token"))?;
        let client = reqwest::Client::new();
        let resp = client
            .post("https://oauth2.googleapis.com/token")
            .form(&[
                ("client_id", tokens.client_id.as_str()),
                ("client_secret", tokens.client_secret.as_str()),
                ("refresh_token", refresh.as_str()),
                ("grant_type", "refresh_token"),
            ])
            .send()
            .await
            .map_err(|e| AppError::msg(format!("refresh: {e}")))?
            .error_for_status()
            .map_err(|e| AppError::msg(format!("refresh status: {e}")))?
            .json::<TokenResponse>()
            .await
            .map_err(|e| AppError::msg(format!("refresh parse: {e}")))?;
        tokens.access_token = resp.access_token;
        tokens.expires_at = resp.expires_in.map(|s| now + s);
        vault.set_google_tokens(Some(tokens.clone()))?;
    }

    Ok(tokens.access_token)
}

async fn find_backup_file(access_token: &str) -> AppResult<Option<String>> {
    let client = reqwest::Client::new();
    let q = format!("name = '{DRIVE_FILE_NAME}' and trashed = false");
    let url = format!(
        "https://www.googleapis.com/drive/v3/files?q={}&spaces=drive&fields=files(id,name)",
        urlencoding::encode(&q)
    );
    let list = client
        .get(url)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|e| AppError::msg(format!("drive list: {e}")))?
        .error_for_status()
        .map_err(|e| AppError::msg(format!("drive list status: {e}")))?
        .json::<DriveFileList>()
        .await
        .map_err(|e| AppError::msg(format!("drive list parse: {e}")))?;

    Ok(list.files.and_then(|f| f.into_iter().next().map(|x| x.id)))
}

pub async fn upload_backup(vault: &Vault) -> AppResult<()> {
    let access = ensure_access_token(vault).await?;
    let bytes = vault.encrypted_bytes()?;
    let client = reqwest::Client::new();

    if let Some(file_id) = find_backup_file(&access).await? {
        let url = format!(
            "https://www.googleapis.com/upload/drive/v3/files/{file_id}?uploadType=media"
        );
        client
            .patch(url)
            .bearer_auth(&access)
            .header("Content-Type", "application/octet-stream")
            .body(bytes)
            .send()
            .await
            .map_err(|e| AppError::msg(format!("drive update: {e}")))?
            .error_for_status()
            .map_err(|e| AppError::msg(format!("drive update status: {e}")))?;
    } else {
        let metadata = serde_json::json!({
            "name": DRIVE_FILE_NAME,
            "mimeType": "application/octet-stream"
        });
        let boundary = "relay_boundary";
        let mut body = Vec::new();
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n")
                .as_bytes(),
        );
        body.extend_from_slice(metadata.to_string().as_bytes());
        body.extend_from_slice(
            format!("\r\n--{boundary}\r\nContent-Type: application/octet-stream\r\n\r\n")
                .as_bytes(),
        );
        body.extend_from_slice(&bytes);
        body.extend_from_slice(format!("\r\n--{boundary}--").as_bytes());

        client
            .post("https://www.googleapis.com/upload/drive/v3/files?uploadType=multipart")
            .bearer_auth(&access)
            .header(
                "Content-Type",
                format!("multipart/related; boundary={boundary}"),
            )
            .body(body)
            .send()
            .await
            .map_err(|e| AppError::msg(format!("drive create: {e}")))?
            .error_for_status()
            .map_err(|e| AppError::msg(format!("drive create status: {e}")))?;
    }
    Ok(())
}

pub async fn download_backup(vault: &Vault, passphrase: &str) -> AppResult<()> {
    let access = ensure_access_token(vault).await?;
    let file_id = find_backup_file(&access)
        .await?
        .ok_or_else(|| AppError::msg("no Relay backup on Drive"))?;
    let client = reqwest::Client::new();
    let bytes = client
        .get(format!(
            "https://www.googleapis.com/drive/v3/files/{file_id}?alt=media"
        ))
        .bearer_auth(&access)
        .send()
        .await
        .map_err(|e| AppError::msg(format!("drive download: {e}")))?
        .error_for_status()
        .map_err(|e| AppError::msg(format!("drive download status: {e}")))?
        .bytes()
        .await
        .map_err(|e| AppError::msg(format!("drive body: {e}")))?;

    vault.restore_encrypted(&bytes, passphrase)?;
    Ok(())
}

pub fn unlink(vault: &Vault) -> AppResult<()> {
    vault.set_google_tokens(None)
}

pub fn is_linked(vault: &Vault) -> AppResult<bool> {
    Ok(vault.google_tokens()?.is_some())
}
