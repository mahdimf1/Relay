<p align="center">
  <img src="docs/screenshots/relay-banner.jpg" alt="Relay — SSH · SFTP · Telnet · RDP" width="920" />
</p>

<h1 align="center">Relay</h1>

<p align="center">
  <strong>Modern desktop client for SSH, SFTP, Telnet &amp; in-app RDP</strong><br/>
  Encrypted local vault · Google Drive backup · built with Tauri 2 + Rust
</p>

<p align="center">
  <a href="https://github.com/mahdimf1/Relay/releases"><img alt="Release" src="https://img.shields.io/github/v/release/mahdimf1/Relay?style=flat-square&color=2dd4bf" /></a>
  <a href="https://github.com/mahdimf1/Relay/actions/workflows/release.yml"><img alt="Build" src="https://img.shields.io/github/actions/workflow/status/mahdimf1/Relay/release.yml?style=flat-square&label=build" /></a>
  <img alt="Platforms" src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows-149e8b?style=flat-square" />
  <img alt="License" src="https://img.shields.io/badge/license-MIT-0b0e12?style=flat-square" />
</p>

---

## Screenshots

| SSH terminal + history suggestions | In-app RDP desktop |
| :---: | :---: |
| <img src="docs/screenshots/relay-ssh-terminal.jpg" alt="SSH terminal" width="420" /> | <img src="docs/screenshots/relay-rdp-desktop.jpg" alt="RDP session" width="420" /> |

| Encrypted vault unlock | SFTP browser + Drive sync |
| :---: | :---: |
| <img src="docs/screenshots/relay-vault-unlock.jpg" alt="Vault unlock" width="420" /> | <img src="docs/screenshots/relay-sftp-sync.jpg" alt="SFTP and sync" width="420" /> |

---

## Features

- **SSH** with xterm.js, live resize, and local command-history suggestions (Tab / ↑↓)
- **SFTP** on the same session — browse, upload, download, mkdir, rename, delete
- **Telnet** sessions + quick port scan helpers
- **RDP inside the app** (IronRDP) — no FreeRDP / mstsc required
  - Full screen, Fit / Actual / Stretch, zoom, quality Low·Medium·High
  - Ctrl+Alt+Del, Win key, disconnect
- **Encrypted vault** — Argon2 + AES-256-GCM for hosts & credentials
- **Google Drive backup** of the encrypted vault blob only

## Stack

- **Tauri 2** + **Rust** (`russh`, `russh-sftp`, IronRDP)
- **React** + **TypeScript** + **xterm.js**

---

## Quick start

### Install (release)

Download the latest `.deb` / `.AppImage` / `.exe` / `.msi` from  
**[Releases](https://github.com/mahdimf1/Relay/releases)**.

```bash
# Linux (Debian/Ubuntu)
sudo dpkg -i Relay_*_amd64.deb
relay
```

### Develop from source

**Prerequisites:** Node 20+, Rust stable, Linux Tauri deps (`webkit2gtk`, `libayatana-appindicator`, `libdbus-1-dev`, …).

```bash
# Debian/Ubuntu
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev libdbus-1-dev

npm install
npm run tauri dev
```

Without sudo on Ubuntu, cache headers once:

```bash
bash scripts/setup-sysroot.sh
bash scripts/cargo-check.sh check
```

### Build installers

```bash
# Linux (needs -dev packages)
npm run build:linux

# Linux without host -dev packages (Docker)
npm run build:docker:linux
# → dist-packages/*.deb and *.AppImage

# Windows: use GitHub Actions tag v* or build on a Windows PC
npm run build:windows
```

---

## How-to

### 1. Create the vault

1. Launch Relay → set a master passphrase (first run).
2. Unlock with the same passphrase next time.
3. Hosts and credentials stay encrypted at rest (Argon2id + AES-256-GCM).

### 2. Add a host & connect (SSH / Telnet / RDP)

1. **Add host** → pick protocol (`ssh` / `telnet` / `rdp`).
2. Fill address, port, username, auth (password or SSH private key for SSH).
3. For RDP, optional **domain** (e.g. `exirpd.local`).
4. Double-click the host or press **Connect**.

SSH opens a terminal tab; RDP opens an **in-app desktop** tab with the toolbar.

### 3. SSH command history suggestions

1. Type commands and press Enter — they are saved locally.
2. Next time, type a prefix → matching history appears.
3. **Tab** or **→** accepts · **↑↓** cycles · **Esc** hides.

### 4. SFTP

1. Connect over **SSH**.
2. Open the **SFTP** chip in the session bar.
3. Browse, upload, download, mkdir, rename, remove.

### 5. In-app RDP controls

| Control | What it does |
| --- | --- |
| **Full screen** | Immersive remote desktop |
| **Scale** | Fit window / Actual size / Stretch |
| **Zoom** | 50%–150% |
| **Quality** | Low = faster frames · High = smoother (resolution set at connect) |
| **Ctrl+Alt+Del** / **Win** | Remote secure attention / Start |
| **Capture keys** | Focus keyboard into the session |
| **Disconnect** | Close the RDP session |

> Tip: for slow links, set **Quality → Low** before connecting (smaller desktop + lower frame rate).

### 6. Google Drive backup

1. Google Cloud → OAuth **Desktop** client.
2. Redirect URI: `http://127.0.0.1:17843/callback`
3. Enable **Google Drive API**.
4. In Relay → **Sync**, paste Client ID / Secret → link account.
5. Upload / download the encrypted blob `relay-vault.backup` (never plaintext).

---

## Security notes

- Master passphrase derives the vault key with Argon2; AES-256-GCM encrypts hosts and credentials at rest.
- Only the encrypted vault is synced to Drive.
- SSH host-key verification is currently accept-all (TOFU UI planned).
- In-app RDP accepts TLS certificates for convenience (same idea as FreeRDP `/cert:ignore`); harden before untrusted networks.

---

## Links

- **Releases:** https://github.com/mahdimf1/Relay/releases
- **Issues:** https://github.com/mahdimf1/Relay/issues
- **CI:** [.github/workflows/release.yml](.github/workflows/release.yml)

<p align="center">
  <sub>Built for operators who want a fast, private, modern remote toolkit.</sub>
</p>
