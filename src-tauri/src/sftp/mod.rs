use russh_sftp::client::SftpSession;
use russh_sftp::protocol::OpenFlags;
use serde::Serialize;
use std::path::Path;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::error::{AppError, AppResult};
use crate::ssh::SessionHub;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SftpEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<u32>,
}

async fn open_sftp(hub: &SessionHub, session_id: &str) -> AppResult<SftpSession> {
    let session = hub.get(session_id)?;
    let handle = session.handle.lock().await;
    let channel = handle
        .channel_open_session()
        .await
        .map_err(|e| AppError::msg(format!("sftp channel: {e}")))?;
    drop(handle);

    channel
        .request_subsystem(true, "sftp")
        .await
        .map_err(|e| AppError::msg(format!("sftp subsystem: {e}")))?;

    SftpSession::new(channel.into_stream())
        .await
        .map_err(|e| AppError::msg(format!("sftp init: {e}")))
}

pub async fn list_dir(
    hub: &SessionHub,
    session_id: &str,
    path: &str,
) -> AppResult<Vec<SftpEntry>> {
    let sftp = open_sftp(hub, session_id).await?;
    let entries = sftp
        .read_dir(path)
        .await
        .map_err(|e| AppError::msg(format!("readdir: {e}")))?;

    let mut out = Vec::new();
    for entry in entries {
        let name = entry.file_name();
        if name == "." || name == ".." {
            continue;
        }
        let meta = entry.metadata();
        let full = if path.ends_with('/') {
            format!("{path}{name}")
        } else {
            format!("{path}/{name}")
        };
        out.push(SftpEntry {
            name,
            path: full,
            is_dir: meta.file_type().is_dir(),
            size: meta.size.unwrap_or(0),
            modified: meta.mtime,
        });
    }
    out.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    });
    Ok(out)
}

pub async fn download_file(
    hub: &SessionHub,
    session_id: &str,
    remote_path: &str,
) -> AppResult<Vec<u8>> {
    let sftp = open_sftp(hub, session_id).await?;
    let mut file = sftp
        .open(remote_path)
        .await
        .map_err(|e| AppError::msg(format!("open: {e}")))?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)
        .await
        .map_err(|e| AppError::msg(format!("read: {e}")))?;
    Ok(buf)
}

pub async fn upload_file(
    hub: &SessionHub,
    session_id: &str,
    remote_path: &str,
    data: &[u8],
) -> AppResult<()> {
    let sftp = open_sftp(hub, session_id).await?;
    let mut file = sftp
        .open_with_flags(
            remote_path,
            OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::WRITE,
        )
        .await
        .map_err(|e| AppError::msg(format!("create: {e}")))?;
    file.write_all(data)
        .await
        .map_err(|e| AppError::msg(format!("write: {e}")))?;
    file.flush()
        .await
        .map_err(|e| AppError::msg(format!("flush: {e}")))?;
    Ok(())
}

pub async fn remove_path(
    hub: &SessionHub,
    session_id: &str,
    remote_path: &str,
    is_dir: bool,
) -> AppResult<()> {
    let sftp = open_sftp(hub, session_id).await?;
    if is_dir {
        sftp.remove_dir(remote_path)
            .await
            .map_err(|e| AppError::msg(format!("rmdir: {e}")))?;
    } else {
        sftp.remove_file(remote_path)
            .await
            .map_err(|e| AppError::msg(format!("rm: {e}")))?;
    }
    Ok(())
}

pub async fn rename_path(
    hub: &SessionHub,
    session_id: &str,
    from: &str,
    to: &str,
) -> AppResult<()> {
    let sftp = open_sftp(hub, session_id).await?;
    sftp.rename(from, to)
        .await
        .map_err(|e| AppError::msg(format!("rename: {e}")))?;
    Ok(())
}

pub async fn mkdir(hub: &SessionHub, session_id: &str, path: &str) -> AppResult<()> {
    let sftp = open_sftp(hub, session_id).await?;
    sftp.create_dir(path)
        .await
        .map_err(|e| AppError::msg(format!("mkdir: {e}")))?;
    Ok(())
}

#[allow(dead_code)]
pub fn parent_dir(path: &str) -> String {
    Path::new(path)
        .parent()
        .map(|p| {
            let s = p.to_string_lossy().to_string();
            if s.is_empty() {
                "/".into()
            } else {
                s
            }
        })
        .unwrap_or_else(|| "/".into())
}
