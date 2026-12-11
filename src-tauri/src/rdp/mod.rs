use std::process::Command;

use crate::error::{AppError, AppResult};
use crate::vault::{AuthMethod, Host};

/// Launch an external RDP client. shortcut: FreeRDP/mstsc only, embed when needed.
pub fn launch(host: &Host) -> AppResult<()> {
    let user = &host.username;
    let domain = host
        .domain
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty());
    let addr = format!("{}:{}", host.host, host.port);
    let password = match &host.auth {
        AuthMethod::Password { password } => password.clone(),
        AuthMethod::PrivateKey { .. } => String::new(),
    };

    #[cfg(target_os = "windows")]
    {
        let win_user = match domain {
            Some(d) => format!("{d}\\{user}"),
            None => user.clone(),
        };
        if !password.is_empty() {
            let _ = Command::new("cmdkey")
                .args([
                    &format!("/generic:TERMSRV/{}", host.host),
                    &format!("/user:{win_user}"),
                    &format!("/pass:{password}"),
                ])
                .status();
        }
        Command::new("mstsc")
            .arg(format!("/v:{addr}"))
            .spawn()
            .map_err(|e| AppError::msg(format!("mstsc: {e}")))?;
        return Ok(());
    }

    #[cfg(not(target_os = "windows"))]
    {
        let bins = ["xfreerdp3", "xfreerdp", "wlfreerdp"];
        for bin in bins {
            let mut cmd = Command::new(bin);
            cmd.arg(format!("/v:{addr}"))
                .arg(format!("/u:{user}"))
                .arg("/cert:ignore")
                .arg("/network:auto");
            if let Some(d) = domain {
                cmd.arg(format!("/d:{d}"));
            }
            if !password.is_empty() {
                cmd.arg(format!("/p:{password}"));
            }
            match cmd.spawn() {
                Ok(_) => return Ok(()),
                Err(_) => continue,
            }
        }
        Err(AppError::msg(
            "No RDP client found. Install FreeRDP (xfreerdp) or use Windows mstsc.",
        ))
    }
}
