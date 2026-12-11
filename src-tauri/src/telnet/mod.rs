use parking_lot::Mutex;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::TcpStream;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::ssh::SessionInfo;
use crate::vault::Host;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TerminalOutput {
    session_id: String,
    data: String,
}

struct TelnetSession {
    writer: tokio::sync::Mutex<OwnedWriteHalf>,
    host_id: String,
    label: String,
}

pub struct TelnetHub {
    inner: Mutex<HashMap<String, Arc<TelnetSession>>>,
}

impl TelnetHub {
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
                protocol: "telnet".into(),
            })
            .collect()
    }

    pub fn has(&self, session_id: &str) -> bool {
        self.inner.lock().contains_key(session_id)
    }

    pub async fn connect(&self, app: AppHandle, host: Host) -> AppResult<SessionInfo> {
        let addr = format!("{}:{}", host.host, host.port);
        let stream = TcpStream::connect(&addr)
            .await
            .map_err(|e| AppError::msg(format!("telnet connect: {e}")))?;
        let (reader, writer) = stream.into_split();
        let session_id = Uuid::new_v4().to_string();
        let label = format!("telnet://{}:{}", host.host, host.port);
        let inner = Arc::new(TelnetSession {
            writer: tokio::sync::Mutex::new(writer),
            host_id: host.id.clone(),
            label: label.clone(),
        });

        spawn_reader(app, session_id.clone(), reader);
        self.inner.lock().insert(session_id.clone(), inner);

        Ok(SessionInfo {
            id: session_id,
            host_id: host.id,
            label,
            protocol: "telnet".into(),
        })
    }

    pub async fn write(&self, session_id: &str, data: &str) -> AppResult<()> {
        let session = self
            .inner
            .lock()
            .get(session_id)
            .cloned()
            .ok_or_else(|| AppError::SessionNotFound(session_id.to_string()))?;
        let mut w = session.writer.lock().await;
        w.write_all(data.as_bytes())
            .await
            .map_err(|e| AppError::msg(format!("telnet write: {e}")))?;
        Ok(())
    }

    pub async fn disconnect(&self, session_id: &str) -> AppResult<()> {
        let session = {
            let mut map = self.inner.lock();
            map.remove(session_id)
                .ok_or_else(|| AppError::SessionNotFound(session_id.to_string()))?
        };
        let mut w = session.writer.lock().await;
        let _ = w.shutdown().await;
        Ok(())
    }
}

fn spawn_reader(app: AppHandle, session_id: String, mut reader: OwnedReadHalf) {
    tokio::spawn(async move {
        let mut buf = [0u8; 4096];
        let mut out = Vec::new();
        loop {
            match reader.read(&mut buf).await {
                Ok(0) => break,
                Ok(n) => {
                    filter_telnet(&buf[..n], &mut out);
                    if !out.is_empty() {
                        let text = String::from_utf8_lossy(&out).to_string();
                        out.clear();
                        let _ = app.emit(
                            "ssh://output",
                            TerminalOutput {
                                session_id: session_id.clone(),
                                data: text,
                            },
                        );
                    }
                }
                Err(_) => break,
            }
        }
        let _ = app.emit(
            "ssh://closed",
            serde_json::json!({ "sessionId": session_id }),
        );
    });
}

/// Strip Telnet IAC negotiations; reply with WONT/DONT when needed later via writer.
/// shortcut: one-way filter only, upgrade when option negotiation is required
fn filter_telnet(input: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    while i < input.len() {
        if input[i] == 255 {
            // IAC
            if i + 1 >= input.len() {
                break;
            }
            let cmd = input[i + 1];
            if cmd == 255 {
                out.push(255);
                i += 2;
                continue;
            }
            if matches!(cmd, 251..=254) {
                // WILL/WONT/DO/DONT + option
                i += 3;
                continue;
            }
            if cmd == 250 {
                // SB ... SE
                i += 2;
                while i < input.len() {
                    if input[i] == 255 && i + 1 < input.len() && input[i + 1] == 240 {
                        i += 2;
                        break;
                    }
                    i += 1;
                }
                continue;
            }
            i += 2;
            continue;
        }
        out.push(input[i]);
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_will() {
        let mut out = Vec::new();
        // IAC WILL ECHO + "hi"
        filter_telnet(&[255, 251, 1, b'h', b'i'], &mut out);
        assert_eq!(out, b"hi");
    }
}
