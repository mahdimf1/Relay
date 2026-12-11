use parking_lot::Mutex;
use russh::client::{self, Handle, Msg};
use russh::keys::ssh_key::PrivateKey;
use russh::keys::{PrivateKeyWithHashAlg, PublicKey};
use russh::{Channel, ChannelMsg, Disconnect};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::vault::{AuthMethod, Host};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub id: String,
    pub host_id: String,
    pub label: String,
    pub protocol: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TerminalOutput {
    session_id: String,
    data: String,
}

#[derive(Clone)]
pub(crate) struct ClientHandler {
    _app: AppHandle,
    _session_id: String,
}

impl client::Handler for ClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        _server_public_key: &PublicKey,
    ) -> Result<bool, Self::Error> {
        // shortcut: skip host-key verify until known_hosts UI, then enforce TOFU
        Ok(true)
    }
}

enum ChannelCmd {
    Data(Vec<u8>),
    Resize { cols: u32, rows: u32 },
}

pub struct SessionInner {
    pub(crate) handle: tokio::sync::Mutex<Handle<ClientHandler>>,
    write_tx: mpsc::UnboundedSender<ChannelCmd>,
    pub(crate) host_id: String,
    pub(crate) label: String,
}

pub struct SessionHub {
    inner: Mutex<HashMap<String, Arc<SessionInner>>>,
}

impl SessionHub {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
        }
    }

    pub fn list(&self) -> Vec<SessionInfo> {
        self.inner
            .lock()
            .iter()
            .map(|(id, s)| SessionInfo {
                id: id.clone(),
                host_id: s.host_id.clone(),
                label: s.label.clone(),
                protocol: "ssh".into(),
            })
            .collect()
    }

    pub fn get(&self, session_id: &str) -> AppResult<Arc<SessionInner>> {
        self.inner
            .lock()
            .get(session_id)
            .cloned()
            .ok_or_else(|| AppError::SessionNotFound(session_id.to_string()))
    }

    pub async fn connect(&self, app: AppHandle, host: Host) -> AppResult<SessionInfo> {
        let session_id = Uuid::new_v4().to_string();
        let config = Arc::new(client::Config::default());
        let handler = ClientHandler {
            _app: app.clone(),
            _session_id: session_id.clone(),
        };

        let mut handle = client::connect(config, (host.host.as_str(), host.port), handler)
            .await
            .map_err(|e| AppError::msg(format!("connect failed: {e}")))?;

        authenticate(&mut handle, &host).await?;

        let channel = handle
            .channel_open_session()
            .await
            .map_err(|e| AppError::msg(format!("channel: {e}")))?;

        channel
            .request_pty(false, "xterm-256color", 120, 40, 0, 0, &[])
            .await
            .map_err(|e| AppError::msg(format!("pty: {e}")))?;
        channel
            .request_shell(true)
            .await
            .map_err(|e| AppError::msg(format!("shell: {e}")))?;

        let (write_tx, write_rx) = mpsc::unbounded_channel::<ChannelCmd>();
        let label = format!("{}@{}:{}", host.username, host.host, host.port);
        let inner = Arc::new(SessionInner {
            handle: tokio::sync::Mutex::new(handle),
            write_tx,
            host_id: host.id.clone(),
            label: label.clone(),
        });

        spawn_io(app, session_id.clone(), channel, write_rx);
        self.inner.lock().insert(session_id.clone(), inner);

        Ok(SessionInfo {
            id: session_id,
            host_id: host.id,
            label,
            protocol: "ssh".into(),
        })
    }

    pub async fn write(&self, session_id: &str, data: &str) -> AppResult<()> {
        let session = self.get(session_id)?;
        session
            .write_tx
            .send(ChannelCmd::Data(data.as_bytes().to_vec()))
            .map_err(|_| AppError::msg("session closed"))?;
        Ok(())
    }

    pub async fn resize(&self, session_id: &str, cols: u32, rows: u32) -> AppResult<()> {
        let session = self.get(session_id)?;
        session
            .write_tx
            .send(ChannelCmd::Resize { cols, rows })
            .map_err(|_| AppError::msg("session closed"))?;
        Ok(())
    }

    pub async fn disconnect(&self, session_id: &str) -> AppResult<()> {
        let session = {
            let mut map = self.inner.lock();
            map.remove(session_id)
                .ok_or_else(|| AppError::SessionNotFound(session_id.to_string()))?
        };
        let handle = session.handle.lock().await;
        let _ = handle
            .disconnect(Disconnect::ByApplication, "bye", "en")
            .await;
        Ok(())
    }
}

fn spawn_io(
    app: AppHandle,
    session_id: String,
    mut channel: Channel<Msg>,
    mut write_rx: mpsc::UnboundedReceiver<ChannelCmd>,
) {
    tokio::spawn(async move {
        loop {
            tokio::select! {
                cmd = write_rx.recv() => {
                    match cmd {
                        Some(ChannelCmd::Data(bytes)) => {
                            // russh data() takes AsyncRead — Cursor guarantees full write
                            if channel
                                .data(std::io::Cursor::new(bytes))
                                .await
                                .is_err()
                            {
                                break;
                            }
                        }
                        Some(ChannelCmd::Resize { cols, rows }) => {
                            let _ = channel.window_change(cols, rows, 0, 0).await;
                        }
                        None => break,
                    }
                }
                msg = channel.wait() => {
                    match msg {
                        Some(ChannelMsg::Data { data }) => {
                            let text = String::from_utf8_lossy(&data).to_string();
                            let _ = app.emit(
                                "ssh://output",
                                TerminalOutput {
                                    session_id: session_id.clone(),
                                    data: text,
                                },
                            );
                        }
                        Some(ChannelMsg::ExtendedData { data, .. }) => {
                            let text = String::from_utf8_lossy(&data).to_string();
                            let _ = app.emit(
                                "ssh://output",
                                TerminalOutput {
                                    session_id: session_id.clone(),
                                    data: text,
                                },
                            );
                        }
                        Some(ChannelMsg::Eof) | None => {
                            let _ = app.emit(
                                "ssh://closed",
                                serde_json::json!({ "sessionId": session_id }),
                            );
                            break;
                        }
                        _ => {}
                    }
                }
            }
        }
    });
}

async fn authenticate(handle: &mut Handle<ClientHandler>, host: &Host) -> AppResult<()> {
    match &host.auth {
        AuthMethod::Password { password } => {
            let result = handle
                .authenticate_password(host.username.as_str(), password.as_str())
                .await
                .map_err(|e| AppError::msg(format!("auth: {e}")))?;
            if !result.success() {
                return Err(AppError::msg("authentication failed"));
            }
        }
        AuthMethod::PrivateKey {
            private_key,
            passphrase,
        } => {
            let key = load_key(private_key, passphrase.as_deref())?;
            let hash_alg = handle
                .best_supported_rsa_hash()
                .await
                .ok()
                .flatten()
                .flatten();
            let key_with = PrivateKeyWithHashAlg::new(Arc::new(key), hash_alg);
            let result = handle
                .authenticate_publickey(host.username.as_str(), key_with)
                .await
                .map_err(|e| AppError::msg(format!("pubkey auth: {e}")))?;
            if !result.success() {
                return Err(AppError::msg("public key authentication failed"));
            }
        }
    }
    Ok(())
}

fn load_key(pem: &str, passphrase: Option<&str>) -> AppResult<PrivateKey> {
    let key = PrivateKey::from_openssh(pem)
        .map_err(|e| AppError::msg(format!("key parse: {e}")))?;
    if key.is_encrypted() {
        let pp = passphrase.ok_or_else(|| AppError::msg("key requires passphrase"))?;
        key.decrypt(pp)
            .map_err(|e| AppError::msg(format!("decrypt key: {e}")))
    } else {
        Ok(key)
    }
}
