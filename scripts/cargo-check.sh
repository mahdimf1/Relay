#!/usr/bin/env bash
# Compiles Relay without sudo by overlaying downloaded GTK/WebKit headers.
# First run: bash scripts/setup-sysroot.sh
set -euo pipefail
source "${HOME}/.cargo/env"
CACHE="${HOME}/.cache/relay-build"
PROJ="$(cd "$(dirname "$0")/.." && pwd)"
if [[ ! -d "$CACHE/merged/include" ]]; then
  echo "Missing sysroot. Run: bash scripts/setup-sysroot.sh" >&2
  exit 1
fi
exec bwrap --ro-bind / / \
  --bind /tmp /tmp \
  --bind "$HOME" "$HOME" \
  --bind "$PROJ" "$PROJ" \
  --ro-bind /usr/lib/x86_64-linux-gnu "$CACHE/orig-syslib" \
  --bind "$CACHE/merged/include" /usr/include \
  --bind "$CACHE/merged/lib" /usr/lib/x86_64-linux-gnu \
  --dev /dev --proc /proc \
  --setenv PATH "$PATH" \
  --setenv HOME "$HOME" \
  --setenv PKG_CONFIG_PATH "$CACHE/merged/pkgconfig:$CACHE/merged/share-pkgconfig" \
  --setenv CARGO_TARGET_DIR "${CARGO_TARGET_DIR:-/tmp/relay-target}" \
  --setenv CARGO_HOME "$HOME/.cargo" \
  --chdir "$PROJ/src-tauri" \
  cargo "$@"
