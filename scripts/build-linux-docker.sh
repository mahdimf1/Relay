#!/usr/bin/env bash
# Produce Linux .deb + AppImage without installing host -dev packages.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/dist-packages"
mkdir -p "$OUT" \
  "$HOME/.cache/relay-docker-cargo" \
  "$HOME/.cache/relay-docker-npm" \
  "$HOME/.cache/relay-docker-target" \
  "$HOME/.cache/relay-docker-rustup"

echo "Building Relay Linux packages in Docker…"
docker run --rm \
  -v "$ROOT:/app" \
  -v "$HOME/.cache/relay-docker-cargo:/root/.cargo" \
  -v "$HOME/.cache/relay-docker-rustup:/root/.rustup" \
  -v "$HOME/.cache/relay-docker-npm:/root/.npm" \
  -v "$HOME/.cache/relay-docker-target:/app/src-tauri/target" \
  -w /app \
  ubuntu:24.04 \
  bash -lc '
    set -euo pipefail
    export DEBIAN_FRONTEND=noninteractive
    export PATH="/root/.cargo/bin:$PATH"

    apt-get update -qq
    apt-get install -y -qq curl ca-certificates build-essential pkg-config \
      libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
      librsvg2-dev patchelf libssl-dev file wget xz-utils \
      libfuse2t64 2>/dev/null || apt-get install -y -qq curl ca-certificates \
      build-essential pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev \
      libayatana-appindicator3-dev librsvg2-dev patchelf libssl-dev file wget \
      xz-utils libfuse2

    if [ ! -x /root/.cargo/bin/rustup ]; then
      curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable
    fi
    # shellcheck disable=SC1091
    source /root/.cargo/env
    rustup default stable
    rustup show

    if ! command -v node >/dev/null 2>&1; then
      curl -fsSL https://deb.nodesource.com/setup_22.x | bash -
      apt-get install -y -qq nodejs
    fi

    # node_modules on external drive may be root-owned / broken — refresh inside container
    rm -rf node_modules
    npm ci || npm install

    npm run tauri build -- --bundles deb,appimage

    mkdir -p /app/dist-packages
    find /app/src-tauri/target/release/bundle -type f \( -name "*.deb" -o -name "*.AppImage" \) \
      -exec cp -vf {} /app/dist-packages/ \;
    ls -lah /app/dist-packages
  '

echo
echo "Done. Installers:"
ls -lah "$OUT"
