# Relay

Modern cross-platform SSH / SFTP / Telnet / RDP desktop client with an encrypted local vault and Google Drive backup.

## Stack

- **Tauri 2** + **Rust** (`russh`, `russh-sftp`, IronRDP, AES-GCM vault)
- **React** + **TypeScript** + **xterm.js**

## Prerequisites

- Node.js 20+
- Rust (stable) via [rustup](https://rustup.rs)
- Linux Tauri deps (`webkit2gtk`, `libayatana-appindicator`, `libdbus-1-dev`, …)

```bash
# Debian/Ubuntu (preferred)
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev libdbus-1-dev
```

Without sudo on Ubuntu, cache headers locally once:

```bash
bash scripts/setup-sysroot.sh
bash scripts/cargo-check.sh check
```

## Run

```bash
npm install
npm run tauri dev
```

If `tauri dev` fails on missing `-dev` packages, install the apt list above (or use the sysroot scripts for `cargo check` / `cargo test`).

## Build installers

### Linux (local, needs `-dev` packages)

```bash
npm run build:linux
# → src-tauri/target/release/bundle/deb/*.deb
# → src-tauri/target/release/bundle/appimage/*.AppImage
```

### Linux without installing host deps (Docker)

```bash
npm run build:docker:linux
# → dist-packages/*.deb and *.AppImage
```

### Windows

Cross-building Windows from Linux is not supported for Tauri. Use one of:

1. **GitHub Actions** (recommended): push a tag `v*` or run workflow **Release builds** → download `.exe` / `.msi` from the release  
2. On a Windows PC: `npm install` then `npm run build:windows`

Installers land under `src-tauri/target/release/bundle/` (or Actions artifacts).

## RDP

RDP sessions open **inside** Relay (IronRDP). Toolbar: full screen, scale/zoom, quality (low/medium/high), Ctrl+Alt+Del, Win key. Quality changes frame rate live; desktop resolution is chosen at connect time.

## Google Drive backup

1. Create a Google Cloud OAuth **Desktop** client.
2. Add redirect URI: `http://127.0.0.1:17843/callback`
3. Enable **Google Drive API**.
4. In Relay → **Sync**, paste Client ID / Secret and link.

Only an encrypted vault blob is uploaded (`relay-vault.backup`).

## Security notes

- Master passphrase derives the vault key with Argon2; AES-256-GCM encrypts hosts and credentials at rest.
- Host key verification is currently accept-all (TOFU UI planned).
