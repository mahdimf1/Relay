//! In-app RDP via IronRDP (no FreeRDP/mstsc).
//! shortcut: full-frame RGBA over events + insecure TLS by default; dirty-rects/JPEG later.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use ironrdp::connector::{self, Credentials};
use ironrdp::graphics::image_processing::PixelFormat;
use ironrdp::pdu::gcc::{ConnectionType, KeyboardType, RdpVersion};
use ironrdp::pdu::rdp::capability_sets::{MajorPlatformType, RailSupportLevel};
use ironrdp::pdu::rdp::client_info::{PerformanceFlags, TimezoneInfo};
use ironrdp::session::image::DecodedImage;
use ironrdp::session::{ActiveStageBuilder, ActiveStageOutput};
use ironrdp_input::{Database, MouseButton, MousePosition, Operation, Scancode, WheelRotations};
use ironrdp_tls::CertificateValidation;
use ironrdp_tokio::reqwest::ReqwestNetworkClient;
use ironrdp_tokio::{FramedWrite as _, TokioFramed};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::ssh::SessionInfo;
use crate::vault::{AuthMethod, Host};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RdpQuality {
    Low,
    Medium,
    High,
}

impl RdpQuality {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "low" => Self::Low,
            "high" => Self::High,
            _ => Self::Medium,
        }
    }

    fn desktop_size(self) -> (u16, u16) {
        match self {
            Self::Low => (1024, 768),
            Self::Medium => (1280, 720),
            Self::High => (1600, 900),
        }
    }

    fn frame_interval(self) -> Duration {
        match self {
            Self::Low => Duration::from_millis(180),
            Self::Medium => Duration::from_millis(90),
            Self::High => Duration::from_millis(45),
        }
    }

    fn performance_flags(self) -> PerformanceFlags {
        match self {
            Self::Low => {
                PerformanceFlags::DISABLE_WALLPAPER
                    | PerformanceFlags::DISABLE_FULLWINDOWDRAG
                    | PerformanceFlags::DISABLE_MENUANIMATIONS
                    | PerformanceFlags::DISABLE_THEMING
                    | PerformanceFlags::DISABLE_CURSOR_SHADOW
            }
            Self::Medium => {
                PerformanceFlags::DISABLE_FULLWINDOWDRAG
                    | PerformanceFlags::DISABLE_MENUANIMATIONS
                    | PerformanceFlags::ENABLE_FONT_SMOOTHING
            }
            Self::High => {
                PerformanceFlags::ENABLE_FONT_SMOOTHING | PerformanceFlags::ENABLE_DESKTOP_COMPOSITION
            }
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RdpFrameEvent {
    session_id: String,
    width: u16,
    height: u16,
    /// RGBA bytes, base64.
    rgba_b64: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RdpClosedEvent {
    session_id: String,
    reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum RdpInputMsg {
    MouseMove { x: u16, y: u16 },
    MouseDown { button: u8, x: u16, y: u16 },
    MouseUp { button: u8, x: u16, y: u16 },
    Wheel { x: u16, y: u16, delta_y: i16 },
    KeyDown { code: String, key: String },
    KeyUp { code: String, key: String },
    /// Ctrl+Alt+Del secure attention sequence
    Cad,
}

enum SessionCmd {
    Input(RdpInputMsg),
    SetQuality(RdpQuality),
    Disconnect,
}

struct RdpSession {
    host_id: String,
    label: String,
    cmd_tx: mpsc::UnboundedSender<SessionCmd>,
}

pub struct RdpHub {
    inner: Arc<Mutex<HashMap<String, Arc<RdpSession>>>>,
}

impl RdpHub {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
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
                protocol: "rdp".into(),
            })
            .collect()
    }

    pub fn has(&self, session_id: &str) -> bool {
        self.inner.lock().contains_key(session_id)
    }

    pub async fn connect(
        &self,
        app: AppHandle,
        host: Host,
        quality: RdpQuality,
    ) -> AppResult<SessionInfo> {
        let password = match &host.auth {
            AuthMethod::Password { password } => password.clone(),
            AuthMethod::PrivateKey { .. } => {
                return Err(AppError::msg("RDP needs a password (not SSH private key)"));
            }
        };
        let domain = host
            .domain
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(str::to_owned);
        let server = host.host.clone();
        let port = host.port;
        let username = host.username.clone();

        let session_id = Uuid::new_v4().to_string();
        let label = format!("rdp://{server}:{port}");
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();

        let hub_slot = Arc::new(RdpSession {
            host_id: host.id.clone(),
            label: label.clone(),
            cmd_tx,
        });
        self.inner.lock().insert(session_id.clone(), hub_slot);

        let sessions = Arc::clone(&self.inner);
        let sid = session_id.clone();
        let app2 = app.clone();
        tokio::spawn(async move {
            let result = run_session(
                app2.clone(),
                sid.clone(),
                server,
                port,
                username,
                password,
                domain,
                quality,
                cmd_rx,
            )
            .await;
            sessions.lock().remove(&sid);
            let reason = match &result {
                Ok(()) => "closed".to_string(),
                Err(e) => e.to_string(),
            };
            let _ = app2.emit(
                "rdp://closed",
                RdpClosedEvent {
                    session_id: sid.clone(),
                    reason: reason.clone(),
                },
            );
            // Keep the tab on errors so the user can read the message.
            if result.is_ok() {
                let _ = app2.emit("ssh://closed", serde_json::json!({ "sessionId": sid }));
            }
        });

        Ok(SessionInfo {
            id: session_id,
            host_id: host.id,
            label,
            protocol: "rdp".into(),
        })
    }

    pub fn input(&self, session_id: &str, msg: RdpInputMsg) -> AppResult<()> {
        self.send(session_id, SessionCmd::Input(msg))
    }

    pub fn set_quality(&self, session_id: &str, quality: RdpQuality) -> AppResult<()> {
        self.send(session_id, SessionCmd::SetQuality(quality))
    }

    pub async fn disconnect(&self, session_id: &str) -> AppResult<()> {
        let session = {
            let mut map = self.inner.lock();
            map.remove(session_id)
                .ok_or_else(|| AppError::SessionNotFound(session_id.to_string()))?
        };
        let _ = session.cmd_tx.send(SessionCmd::Disconnect);
        Ok(())
    }

    fn send(&self, session_id: &str, cmd: SessionCmd) -> AppResult<()> {
        let session = self
            .inner
            .lock()
            .get(session_id)
            .cloned()
            .ok_or_else(|| AppError::SessionNotFound(session_id.to_string()))?;
        session
            .cmd_tx
            .send(cmd)
            .map_err(|_| AppError::msg("RDP session closed"))?;
        Ok(())
    }
}

fn build_config(
    username: String,
    password: String,
    domain: Option<String>,
    quality: RdpQuality,
) -> connector::Config {
    let (width, height) = quality.desktop_size();
    connector::Config {
        credentials: Credentials::UsernamePassword { username, password },
        domain,
        enable_tls: false,
        enable_credssp: true,
        enable_standard_rdp_security: false,
        keyboard_type: KeyboardType::IBM_ENHANCED,
        keyboard_subtype: 0,
        keyboard_layout: 0,
        keyboard_functional_keys_count: 12,
        connection_type: match quality {
            RdpQuality::Low => ConnectionType::Modem,
            RdpQuality::Medium => ConnectionType::BroadbandHigh,
            RdpQuality::High => ConnectionType::Lan,
        },
        ime_file_name: String::new(),
        dig_product_id: String::new(),
        desktop_size: connector::DesktopSize { width, height },
        monitor_layout: None,
        bitmap: None,
        client_build: 0,
        client_name: "Relay".to_owned(),
        client_dir: "C:\\Windows\\System32\\mstscax.dll".to_owned(),
        #[cfg(windows)]
        platform: MajorPlatformType::WINDOWS,
        #[cfg(target_os = "macos")]
        platform: MajorPlatformType::MACINTOSH,
        #[cfg(target_os = "linux")]
        platform: MajorPlatformType::UNIX,
        #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
        platform: MajorPlatformType::UNSPECIFIED,
        enable_server_pointer: true,
        request_data: None,
        autologon: true,
        #[allow(deprecated)]
        enable_audio_playback: false,
        enable_audio_capture: false,
        audio_playback_mode: None,
        compression_type: None,
        pointer_software_rendering: true,
        multitransport_flags: None,
        support_dyn_vc_gfx_protocol: false,
        rdp_version: RdpVersion::V5_PLUS,
        performance_flags: quality.performance_flags(),
        desktop_scale_factor: 0,
        desktop_physical_size: None,
        desktop_orientation: None,
        device_scale_factor: None,
        monitor_extended_layout: None,
        relative_mouse_input: false,
        hardware_id: None,
        license_cache: None,
        timezone_info: TimezoneInfo::default(),
        alternate_shell: String::new(),
        work_dir: String::new(),
        remote_application_mode: false,
        rail_support_level: RailSupportLevel::empty(),
    }
}

async fn run_session(
    app: AppHandle,
    session_id: String,
    server: String,
    port: u16,
    username: String,
    password: String,
    domain: Option<String>,
    quality: RdpQuality,
    mut cmd_rx: mpsc::UnboundedReceiver<SessionCmd>,
) -> AppResult<()> {
    let addr = format!("{server}:{port}");
    let stream = tokio::time::timeout(Duration::from_secs(12), TcpStream::connect(&addr))
        .await
        .map_err(|_| AppError::msg(format!("RDP TCP timeout: {addr}")))?
        .map_err(|e| AppError::msg(format!("RDP TCP {addr}: {e}")))?;
    let client_addr = stream
        .local_addr()
        .map_err(|e| AppError::msg(format!("local addr: {e}")))?;

    let config = build_config(username, password, domain, quality);
    let mut frame_interval = quality.frame_interval();

    let handshake = async {
        let mut framed = TokioFramed::new(stream);
        let mut connector = connector::ClientConnector::new(config, client_addr);

        let should_upgrade = ironrdp_tokio::connect_begin(&mut framed, &mut connector)
            .await
            .map_err(|e| AppError::msg(format!("RDP begin: {e}")))?;

        let (initial_stream, leftover) = framed.into_inner();
        let (tls_stream, tls_cert) = ironrdp_tls::upgrade_with_certificate_validation(
            initial_stream,
            &server,
            CertificateValidation::DangerouslyAcceptInvalidCertificate,
        )
        .await
        .map_err(|e| AppError::msg(format!("RDP TLS: {e}")))?;

        let upgraded = ironrdp_tokio::mark_as_upgraded(should_upgrade, &mut connector);
        let mut framed = TokioFramed::new_with_leftover(tls_stream, leftover);

        let server_public_key = ironrdp_tls::extract_tls_server_public_key(&tls_cert)
            .ok_or_else(|| AppError::msg("RDP: missing TLS public key"))?
            .to_owned();

        let mut network_client = ReqwestNetworkClient::new();
        let connection_result = ironrdp_tokio::connect_finalize(
            upgraded,
            connector,
            &mut framed,
            &mut network_client,
            connector::ServerName::new(server.clone()),
            server_public_key,
            None,
        )
        .await
        .and_then(connector::ConnectionOutcome::into_connected)
        .map_err(|e| AppError::msg(format!("RDP auth/handshake: {e}")))?;

        Ok::<_, AppError>((connection_result, framed))
    };

    let (connection_result, mut framed) =
        tokio::time::timeout(Duration::from_secs(45), handshake)
            .await
            .map_err(|_| AppError::msg("RDP handshake timeout (45s)"))??;

    let mut image = DecodedImage::new(
        PixelFormat::RgbA32,
        connection_result.desktop_size.width,
        connection_result.desktop_size.height,
    );

    let mut active_stage = ActiveStageBuilder {
        static_channels: connection_result.static_channels,
        user_channel_id: connection_result.user_channel_id,
        io_channel_id: connection_result.io_channel_id,
        message_channel_id: connection_result.message_channel_id,
        share_id: connection_result.share_id,
        compression_type: connection_result.compression_type,
        enable_server_pointer: connection_result.enable_server_pointer,
        pointer_software_rendering: connection_result.pointer_software_rendering,
    }
    .build();

    let mut input_db = Database::new();
    let mut last_frame = Instant::now() - frame_interval;
    let mut dirty = true;

    let _ = emit_frame(
        &app,
        &session_id,
        &image,
        &mut last_frame,
        true,
        frame_interval,
    );

    loop {
        tokio::select! {
            cmd = cmd_rx.recv() => {
                match cmd {
                    None | Some(SessionCmd::Disconnect) => break,
                    Some(SessionCmd::SetQuality(q)) => {
                        // Live session: frame rate only. Desktop size needs reconnect.
                        frame_interval = q.frame_interval();
                    }
                    Some(SessionCmd::Input(msg)) => {
                        let ops = input_to_ops(msg);
                        if ops.is_empty() {
                            continue;
                        }
                        let events = input_db.apply(ops);
                        if events.is_empty() {
                            continue;
                        }
                        let outputs = active_stage
                            .process_fastpath_input(&mut image, &events)
                            .map_err(|e| AppError::msg(format!("RDP input: {e}")))?;
                        if handle_outputs(
                            &app,
                            &session_id,
                            &mut framed,
                            &image,
                            outputs,
                            &mut dirty,
                            &mut last_frame,
                            frame_interval,
                        )
                        .await?
                        {
                            return Ok(());
                        }
                    }
                }
            }
            read = framed.read_pdu() => {
                let (action, payload) = read.map_err(|e| AppError::msg(format!("RDP read: {e}")))?;
                let outputs = active_stage
                    .process(&mut image, action, &payload, framed.last_read_at())
                    .map_err(|e| AppError::msg(format!("RDP process: {e}")))?;
                if handle_outputs(
                    &app,
                    &session_id,
                    &mut framed,
                    &image,
                    outputs,
                    &mut dirty,
                    &mut last_frame,
                    frame_interval,
                )
                .await?
                {
                    return Ok(());
                }
            }
        }
    }
    Ok(())
}

/// Apply ActiveStage outputs. Returns `true` when the session should terminate.
async fn handle_outputs<S>(
    app: &AppHandle,
    session_id: &str,
    framed: &mut TokioFramed<S>,
    image: &DecodedImage,
    outputs: Vec<ActiveStageOutput>,
    dirty: &mut bool,
    last_frame: &mut Instant,
    frame_interval: Duration,
) -> AppResult<bool>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + Sync,
{
    for out in outputs {
        match out {
            ActiveStageOutput::ResponseFrame(frame) => {
                framed
                    .write_all(&frame)
                    .await
                    .map_err(|e| AppError::msg(format!("RDP write: {e}")))?;
            }
            ActiveStageOutput::GraphicsUpdate(_) => *dirty = true,
            ActiveStageOutput::Terminate(_) => return Ok(true),
            _ => {}
        }
    }
    if *dirty && emit_frame(app, session_id, image, last_frame, false, frame_interval) {
        *dirty = false;
    }
    Ok(false)
}

fn emit_frame(
    app: &AppHandle,
    session_id: &str,
    image: &DecodedImage,
    last_frame: &mut Instant,
    force: bool,
    min_interval: Duration,
) -> bool {
    if !force && last_frame.elapsed() < min_interval {
        return false;
    }
    *last_frame = Instant::now();
    let _ = app.emit(
        "rdp://frame",
        RdpFrameEvent {
            session_id: session_id.to_string(),
            width: image.width(),
            height: image.height(),
            rgba_b64: B64.encode(image.data()),
        },
    );
    true
}

fn input_to_ops(msg: RdpInputMsg) -> Vec<Operation> {
    match msg {
        RdpInputMsg::MouseMove { x, y } => {
            vec![Operation::MouseMove(MousePosition { x, y })]
        }
        RdpInputMsg::MouseDown { button, x, y } => {
            let mut ops = vec![Operation::MouseMove(MousePosition { x, y })];
            if let Some(b) = MouseButton::from_web_button(button) {
                ops.push(Operation::MouseButtonPressed(b));
            }
            ops
        }
        RdpInputMsg::MouseUp { button, x, y } => {
            let mut ops = vec![Operation::MouseMove(MousePosition { x, y })];
            if let Some(b) = MouseButton::from_web_button(button) {
                ops.push(Operation::MouseButtonReleased(b));
            }
            ops
        }
        RdpInputMsg::Wheel { x, y, delta_y } => {
            vec![
                Operation::MouseMove(MousePosition { x, y }),
                Operation::WheelRotations(WheelRotations {
                    is_vertical: true,
                    rotation_units: (-delta_y / 40).clamp(-15, 15),
                }),
            ]
        }
        RdpInputMsg::KeyDown { code, key } => key_ops(&code, &key, true),
        RdpInputMsg::KeyUp { code, key } => key_ops(&code, &key, false),
        RdpInputMsg::Cad => {
            let ctrl = Scancode::from_u8(false, 0x1D);
            let alt = Scancode::from_u8(false, 0x38);
            let del = Scancode::from_u8(true, 0x53);
            vec![
                Operation::KeyPressed(ctrl),
                Operation::KeyPressed(alt),
                Operation::KeyPressed(del),
                Operation::KeyReleased(del),
                Operation::KeyReleased(alt),
                Operation::KeyReleased(ctrl),
            ]
        }
    }
}

fn key_ops(code: &str, key: &str, down: bool) -> Vec<Operation> {
    if let Some(sc) = map_code_to_scancode(code) {
        return vec![if down {
            Operation::KeyPressed(sc)
        } else {
            Operation::KeyReleased(sc)
        }];
    }
    let mut chars = key.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if !c.is_control() {
            return vec![if down {
                Operation::UnicodeKeyPressed(c)
            } else {
                Operation::UnicodeKeyReleased(c)
            }];
        }
    }
    Vec::new()
}

/// PC AT set 1 scancodes for common KeyboardEvent.code values.
fn map_code_to_scancode(code: &str) -> Option<Scancode> {
    let (extended, c) = match code {
        "Escape" => (false, 0x01),
        "Digit1" | "Key1" => (false, 0x02),
        "Digit2" => (false, 0x03),
        "Digit3" => (false, 0x04),
        "Digit4" => (false, 0x05),
        "Digit5" => (false, 0x06),
        "Digit6" => (false, 0x07),
        "Digit7" => (false, 0x08),
        "Digit8" => (false, 0x09),
        "Digit9" => (false, 0x0A),
        "Digit0" => (false, 0x0B),
        "Minus" => (false, 0x0C),
        "Equal" => (false, 0x0D),
        "Backspace" => (false, 0x0E),
        "Tab" => (false, 0x0F),
        "KeyQ" => (false, 0x10),
        "KeyW" => (false, 0x11),
        "KeyE" => (false, 0x12),
        "KeyR" => (false, 0x13),
        "KeyT" => (false, 0x14),
        "KeyY" => (false, 0x15),
        "KeyU" => (false, 0x16),
        "KeyI" => (false, 0x17),
        "KeyO" => (false, 0x18),
        "KeyP" => (false, 0x19),
        "BracketLeft" => (false, 0x1A),
        "BracketRight" => (false, 0x1B),
        "Enter" => (false, 0x1C),
        "ControlLeft" => (false, 0x1D),
        "KeyA" => (false, 0x1E),
        "KeyS" => (false, 0x1F),
        "KeyD" => (false, 0x20),
        "KeyF" => (false, 0x21),
        "KeyG" => (false, 0x22),
        "KeyH" => (false, 0x23),
        "KeyJ" => (false, 0x24),
        "KeyK" => (false, 0x25),
        "KeyL" => (false, 0x26),
        "Semicolon" => (false, 0x27),
        "Quote" => (false, 0x28),
        "Backquote" => (false, 0x29),
        "ShiftLeft" => (false, 0x2A),
        "Backslash" => (false, 0x2B),
        "KeyZ" => (false, 0x2C),
        "KeyX" => (false, 0x2D),
        "KeyC" => (false, 0x2E),
        "KeyV" => (false, 0x2F),
        "KeyB" => (false, 0x30),
        "KeyN" => (false, 0x31),
        "KeyM" => (false, 0x32),
        "Comma" => (false, 0x33),
        "Period" => (false, 0x34),
        "Slash" => (false, 0x35),
        "ShiftRight" => (false, 0x36),
        "AltLeft" => (false, 0x38),
        "Space" => (false, 0x39),
        "CapsLock" => (false, 0x3A),
        "F1" => (false, 0x3B),
        "F2" => (false, 0x3C),
        "F3" => (false, 0x3D),
        "F4" => (false, 0x3E),
        "F5" => (false, 0x3F),
        "F6" => (false, 0x40),
        "F7" => (false, 0x41),
        "F8" => (false, 0x42),
        "F9" => (false, 0x43),
        "F10" => (false, 0x44),
        "F11" => (false, 0x57),
        "F12" => (false, 0x58),
        "ControlRight" => (true, 0x1D),
        "AltRight" => (true, 0x38),
        "ArrowUp" => (true, 0x48),
        "ArrowLeft" => (true, 0x4B),
        "ArrowRight" => (true, 0x4D),
        "ArrowDown" => (true, 0x50),
        "Insert" => (true, 0x52),
        "Delete" => (true, 0x53),
        "Home" => (true, 0x47),
        "End" => (true, 0x4F),
        "PageUp" => (true, 0x49),
        "PageDown" => (true, 0x51),
        "MetaLeft" | "OSLeft" => (true, 0x5B),
        "MetaRight" | "OSRight" => (true, 0x5C),
        _ => return None,
    };
    Some(Scancode::from_u8(extended, c))
}
