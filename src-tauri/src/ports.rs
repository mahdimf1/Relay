use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::time::Duration;

use crate::error::{AppError, AppResult};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListeningPort {
    pub port: u16,
    pub address: String,
    pub state: String,
}

/// Local listening TCP ports (Linux /proc).
pub fn list_local_listening() -> AppResult<Vec<ListeningPort>> {
    #[cfg(target_os = "linux")]
    {
        let mut out = BTreeSet::new();
        for path in ["/proc/net/tcp", "/proc/net/tcp6"] {
            let Ok(text) = fs::read_to_string(path) else {
                continue;
            };
            for (i, line) in text.lines().enumerate() {
                if i == 0 {
                    continue;
                }
                let cols: Vec<&str> = line.split_whitespace().collect();
                if cols.len() < 4 || cols[3] != "0A" {
                    continue;
                }
                if let Some((addr, port)) = parse_hex_endpoint(cols[1]) {
                    out.insert((port, addr));
                }
            }
        }
        Ok(out
            .into_iter()
            .map(|(port, address)| ListeningPort {
                port,
                address,
                state: "LISTEN".into(),
            })
            .collect())
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(Vec::new())
    }
}

fn parse_hex_endpoint(s: &str) -> Option<(String, u16)> {
    let (ip_hex, port_hex) = s.split_once(':')?;
    let port = u16::from_str_radix(port_hex, 16).ok()?;
    let address = if ip_hex.len() == 8 {
        let n = u32::from_str_radix(ip_hex, 16).ok()?;
        format!(
            "{}.{}.{}.{}",
            n & 0xff,
            (n >> 8) & 0xff,
            (n >> 16) & 0xff,
            (n >> 24) & 0xff
        )
    } else {
        ":::".into()
    };
    Some((address, port))
}

/// Probe common ports on a remote host.
pub async fn scan_host(host: String) -> AppResult<Vec<u16>> {
    let host = host.trim().to_string();
    if host.is_empty() {
        return Err(AppError::msg("enter host/IP first"));
    }

    let candidates: Vec<u16> = [
        21u16, 22, 23, 25, 53, 80, 110, 139, 143, 443, 445, 993, 995, 1433, 1521, 3306, 3389,
        5432, 5900, 6379, 8080, 8443, 2323, 2222, 2023, 10023,
    ]
    .into_iter()
    .chain([23, 2323])
    .collect::<BTreeSet<_>>()
    .into_iter()
    .chain((1u16..=1024).step_by(1))
    .collect::<BTreeSet<_>>()
    .into_iter()
    .collect();

    // Cap scan breadth for UX — full 1..1024 in parallel with short timeout
    let mut handles = Vec::with_capacity(candidates.len());
    for port in candidates {
        let h = host.clone();
        handles.push(tokio::spawn(async move {
            let connected = tokio::time::timeout(
                Duration::from_millis(200),
                tokio::net::TcpStream::connect((h.as_str(), port)),
            )
            .await
            .map(|r| r.is_ok())
            .unwrap_or(false);
            connected.then_some(port)
        }));
    }

    let mut open = Vec::new();
    for h in handles {
        if let Ok(Some(p)) = h.await {
            open.push(p);
        }
    }
    open.sort_unstable();
    Ok(open)
}
