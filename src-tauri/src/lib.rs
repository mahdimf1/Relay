mod error;
mod ports;
mod rdp;
mod sftp;
mod ssh;
mod sync;
mod telnet;
mod vault;

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde::Deserialize;
use std::sync::Arc;
use tauri::State;

use error::AppResult;
use ssh::{SessionHub, SessionInfo};
use vault::{AuthMethod, Host, Protocol, Vault};

pub struct AppState {
    pub vault: Vault,
    pub sessions: SessionHub,
    pub telnet: telnet::TelnetHub,
    pub rdp: rdp::RdpHub,
}

#[tauri::command]
fn vault_status(state: State<'_, Arc<AppState>>) -> AppResult<serde_json::Value> {
    Ok(serde_json::json!({
        "initialized": state.vault.is_initialized(),
        "unlocked": state.vault.is_unlocked(),
    }))
}

#[tauri::command]
fn vault_initialize(state: State<'_, Arc<AppState>>, passphrase: String) -> AppResult<()> {
    state.vault.initialize(&passphrase)
}

#[tauri::command]
fn vault_unlock(state: State<'_, Arc<AppState>>, passphrase: String) -> AppResult<()> {
    state.vault.unlock(&passphrase)
}

#[tauri::command]
fn vault_lock(state: State<'_, Arc<AppState>>) -> AppResult<()> {
    state.vault.lock();
    Ok(())
}

#[tauri::command]
fn list_hosts(state: State<'_, Arc<AppState>>) -> AppResult<Vec<Host>> {
    state.vault.list_hosts()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HostInput {
    id: Option<String>,
    name: String,
    host: String,
    port: u16,
    username: String,
    auth: AuthMethod,
    #[serde(default)]
    protocol: Protocol,
    domain: Option<String>,
    group: Option<String>,
    tags: Option<Vec<String>>,
    notes: Option<String>,
}

#[tauri::command]
fn upsert_host(state: State<'_, Arc<AppState>>, input: HostInput) -> AppResult<Host> {
    let now = chrono::Utc::now();
    let host = Host {
        id: input.id.unwrap_or_default(),
        name: input.name,
        host: input.host,
        port: input.port,
        username: input.username,
        auth: input.auth,
        protocol: input.protocol,
        domain: input.domain.filter(|d| !d.trim().is_empty()),
        group: input.group,
        tags: input.tags.unwrap_or_default(),
        notes: input.notes,
        created_at: now,
        updated_at: now,
    };
    state.vault.upsert_host(host)
}

#[tauri::command]
fn delete_host(state: State<'_, Arc<AppState>>, id: String) -> AppResult<()> {
    state.vault.delete_host(&id)
}

#[tauri::command]
async fn connect_ssh(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    host_id: String,
    rdp_quality: Option<String>,
) -> AppResult<SessionInfo> {
    let host = state.vault.get_host(&host_id)?;
    match host.protocol {
        Protocol::Ssh => state.sessions.connect(app, host).await,
        Protocol::Telnet => state.telnet.connect(app, host).await,
        Protocol::Rdp => {
            let quality = rdp_quality
                .as_deref()
                .map(rdp::RdpQuality::parse)
                .unwrap_or(rdp::RdpQuality::Medium);
            state.rdp.connect(app, host, quality).await
        }
    }
}

#[tauri::command]
async fn ssh_write(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    data: String,
) -> AppResult<()> {
    if state.telnet.has(&session_id) {
        state.telnet.write(&session_id, &data).await
    } else {
        state.sessions.write(&session_id, &data).await
    }
}

#[tauri::command]
async fn ssh_resize(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    cols: u32,
    rows: u32,
) -> AppResult<()> {
    if state.telnet.has(&session_id) {
        Ok(())
    } else {
        state.sessions.resize(&session_id, cols, rows).await
    }
}

#[tauri::command]
async fn ssh_disconnect(state: State<'_, Arc<AppState>>, session_id: String) -> AppResult<()> {
    if state.telnet.has(&session_id) {
        state.telnet.disconnect(&session_id).await
    } else if state.rdp.has(&session_id) {
        state.rdp.disconnect(&session_id).await
    } else {
        state.sessions.disconnect(&session_id).await
    }
}

#[tauri::command]
fn rdp_input(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    event: rdp::RdpInputMsg,
) -> AppResult<()> {
    state.rdp.input(&session_id, event)
}

#[tauri::command]
fn rdp_set_quality(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    quality: String,
) -> AppResult<()> {
    state
        .rdp
        .set_quality(&session_id, rdp::RdpQuality::parse(&quality))
}

#[tauri::command]
fn list_sessions(state: State<'_, Arc<AppState>>) -> Vec<SessionInfo> {
    let mut all = state.sessions.list();
    all.extend(state.telnet.list());
    all.extend(state.rdp.list());
    all
}

#[tauri::command]
async fn sftp_list(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    path: String,
) -> AppResult<Vec<sftp::SftpEntry>> {
    sftp::list_dir(&state.sessions, &session_id, &path).await
}

#[tauri::command]
async fn sftp_download(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    path: String,
) -> AppResult<String> {
    let bytes = sftp::download_file(&state.sessions, &session_id, &path).await?;
    Ok(B64.encode(bytes))
}

#[tauri::command]
async fn sftp_upload(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    path: String,
    data_b64: String,
) -> AppResult<()> {
    let data = B64
        .decode(data_b64)
        .map_err(|e| error::AppError::msg(e.to_string()))?;
    sftp::upload_file(&state.sessions, &session_id, &path, &data).await
}

#[tauri::command]
async fn sftp_remove(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    path: String,
    is_dir: bool,
) -> AppResult<()> {
    sftp::remove_path(&state.sessions, &session_id, &path, is_dir).await
}

#[tauri::command]
async fn sftp_rename(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    from: String,
    to: String,
) -> AppResult<()> {
    sftp::rename_path(&state.sessions, &session_id, &from, &to).await
}

#[tauri::command]
async fn sftp_mkdir(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    path: String,
) -> AppResult<()> {
    sftp::mkdir(&state.sessions, &session_id, &path).await
}

#[tauri::command]
fn google_auth_url(cfg: sync::GoogleAuthConfig) -> String {
    sync::auth_url(&cfg)
}

#[tauri::command]
async fn google_complete_oauth(
    state: State<'_, Arc<AppState>>,
    cfg: sync::GoogleAuthConfig,
) -> AppResult<bool> {
    sync::complete_oauth(&state.vault, cfg).await?;
    Ok(true)
}

#[tauri::command]
async fn google_upload(state: State<'_, Arc<AppState>>) -> AppResult<()> {
    sync::upload_backup(&state.vault).await
}

#[tauri::command]
async fn google_download(
    state: State<'_, Arc<AppState>>,
    passphrase: String,
) -> AppResult<()> {
    sync::download_backup(&state.vault, &passphrase).await
}

#[tauri::command]
fn google_unlink(state: State<'_, Arc<AppState>>) -> AppResult<()> {
    sync::unlink(&state.vault)
}

#[tauri::command]
fn google_linked(state: State<'_, Arc<AppState>>) -> AppResult<bool> {
    sync::is_linked(&state.vault)
}

#[tauri::command]
fn read_local_file(path: String) -> AppResult<String> {
    std::fs::read_to_string(&path).map_err(|e| error::AppError::msg(format!("read {path}: {e}")))
}

#[tauri::command]
fn list_listening_ports() -> AppResult<Vec<ports::ListeningPort>> {
    ports::list_local_listening()
}

#[tauri::command]
async fn scan_host_ports(host: String) -> AppResult<Vec<u16>> {
    ports::scan_host(host).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // ironrdp-tls / rustls need an explicit process-wide provider when features collide.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    let vault = Vault::new().expect("vault init");
    let state = Arc::new(AppState {
        vault,
        sessions: SessionHub::new(),
        telnet: telnet::TelnetHub::new(),
        rdp: rdp::RdpHub::new(),
    });

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            vault_status,
            vault_initialize,
            vault_unlock,
            vault_lock,
            list_hosts,
            upsert_host,
            delete_host,
            connect_ssh,
            ssh_write,
            ssh_resize,
            ssh_disconnect,
            rdp_input,
            rdp_set_quality,
            list_sessions,
            sftp_list,
            sftp_download,
            sftp_upload,
            sftp_remove,
            sftp_rename,
            sftp_mkdir,
            google_auth_url,
            google_complete_oauth,
            google_upload,
            google_download,
            google_unlink,
            google_linked,
            read_local_file,
            list_listening_ports,
            scan_host_ports,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Relay");
}
