#!/usr/bin/env bash
# Downloads Ubuntu -dev packages into ~/.cache/relay-build (no sudo).
set -euo pipefail
CACHE="${HOME}/.cache/relay-build"
mkdir -p "$CACHE/debs" "$CACHE/sysroot" "$CACHE/merged/pkgconfig" \
  "$CACHE/merged/share-pkgconfig" "$CACHE/merged/include" "$CACHE/merged/lib" \
  "$CACHE/orig-syslib"
python3 - <<'PY'
import subprocess
from pathlib import Path
cache = Path.home() / ".cache" / "relay-build"
roots = "libdbus-1-dev libwebkit2gtk-4.1-dev libjavascriptcoregtk-4.1-dev libsoup-3.0-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev".split()
seen, stack = set(), list(roots)
while stack:
    p = stack.pop()
    if p in seen:
        continue
    seen.add(p)
    try:
        out = subprocess.check_output(["apt-cache", "depends", p], text=True, stderr=subprocess.DEVNULL)
    except subprocess.CalledProcessError:
        continue
    for line in out.splitlines():
        line = line.strip()
        if line.startswith("Depends:"):
            dep = line.split(":", 1)[1].strip().split()[0]
            if dep.startswith("<") or dep.startswith("|"):
                continue
            dep = dep.split(":")[0]
            if dep and dep not in seen:
                stack.append(dep)
status = subprocess.check_output(["dpkg-query", "-W", "-f", "${Package}\t${Status}\n"], text=True)
installed = {line.split("\t", 1)[0] for line in status.splitlines() if line.endswith("\tinstall ok installed")}
missing = sorted(p for p in seen if p not in installed)
(cache / "missing.txt").write_text("\n".join(missing) + "\n")
print(f"missing packages: {len(missing)}")
PY
cd "$CACHE/debs"
# shellcheck disable=SC2046
apt-get download $(cat "$CACHE/missing.txt")
for d in *.deb; do dpkg-deb -x "$d" "$CACHE/sysroot"; done
rm -rf "$CACHE/merged/include" "$CACHE/merged/lib" "$CACHE/merged/pkgconfig" "$CACHE/merged/share-pkgconfig"
mkdir -p "$CACHE/merged/include" "$CACHE/merged/lib" "$CACHE/merged/pkgconfig" "$CACHE/merged/share-pkgconfig"
cp -a /usr/include/. "$CACHE/merged/include/"
cp -a "$CACHE/sysroot/usr/include/." "$CACHE/merged/include/"
[[ -d /usr/lib/x86_64-linux-gnu/pkgconfig ]] && cp -a /usr/lib/x86_64-linux-gnu/pkgconfig/. "$CACHE/merged/pkgconfig/" || true
cp -a "$CACHE/sysroot/usr/lib/x86_64-linux-gnu/pkgconfig/." "$CACHE/merged/pkgconfig/" 2>/dev/null || true
[[ -d /usr/share/pkgconfig ]] && cp -a /usr/share/pkgconfig/. "$CACHE/merged/share-pkgconfig/" || true
[[ -d "$CACHE/sysroot/usr/share/pkgconfig" ]] && cp -a "$CACHE/sysroot/usr/share/pkgconfig/." "$CACHE/merged/share-pkgconfig/" || true
for f in /usr/lib/x86_64-linux-gnu/*; do
  ln -s "$CACHE/orig-syslib/$(basename "$f")" "$CACHE/merged/lib/$(basename "$f")"
done
rsync -a "$CACHE/sysroot/usr/lib/x86_64-linux-gnu/" "$CACHE/merged/lib/"
export PKG_CONFIG_PATH="$CACHE/merged/pkgconfig:$CACHE/merged/share-pkgconfig"
pkg-config --exists webkit2gtk-4.1 dbus-1
echo "sysroot ready at $CACHE"
