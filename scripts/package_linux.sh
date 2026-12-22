#!/usr/bin/env bash
# Package eris for Linux: .deb + AppImage (eris, task 11.3).
#
# Builds the release CLI, then produces:
#   dist/eris_<version>_amd64.deb   (hand-rolled DEBIAN layout + dpkg-deb)
#   dist/eris_<version>_x86_64.AppImage (AppDir + appimagetool)
#
# Experimental builds (feature experimental-build) get a
# "-experimental" artifact-name suffix and the DO-NOT-DISTRIBUTE marker.
#
# Usage: scripts/package_linux.sh [--experimental]
set -euo pipefail
cd "$(dirname "$0")/.."
REPO_ROOT="$PWD"
DIST="$REPO_ROOT/dist"
VERSION="$(cargo metadata --no-deps --format-version 1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["packages"][0]["version"])')"
EXPERIMENTAL="${1:-}"

FEATURES=""
SUFFIX=""
MARKER=""
if [ "$EXPERIMENTAL" = "--experimental" ]; then
    FEATURES="--features experimental-build"
    SUFFIX="-experimental"
    MARKER=" (LOCAL DEVELOPMENT BUILD - DO NOT DISTRIBUTE)"
fi

echo "== building eris v${VERSION}${MARKER}"
cargo build --release -p eris-cli $FEATURES
mkdir -p "$DIST"

BIN="target/release/eris"
STAGE="$DIST/stage"
rm -rf "$STAGE"
mkdir -p "$STAGE/usr/bin" "$STAGE/usr/share/applications" "$STAGE/usr/share/icons/hicolor/256x256/apps"
cp "$BIN" "$STAGE/usr/bin/eris"

# Desktop entry + icon placeholder (simple PNG generated with python).
cat > "$STAGE/usr/share/applications/eris.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=eris${MARKER}
Exec=eris
Icon=eris
Categories=AudioVideo;Audio;
EOF
python3 - "$STAGE/usr/share/icons/hicolor/256x256/apps/eris.png" <<'EOF'
import struct, zlib, sys
# Minimal 256x256 solid-color PNG (accent blue) — placeholder icon.
w = h = 256
raw = b""
for _ in range(h):
    raw += b"\x00" + bytes([0x4F, 0x9D, 0xFF] * w)
def chunk(tag, data):
    c = struct.pack(">I", len(data)) + tag + data
    return c + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
png = (b"\x89PNG\r\n\x1a\n"
       + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
       + chunk(b"IDAT", zlib.compress(raw))
       + chunk(b"IEND", b""))
open(sys.argv[1], "wb").write(png)
EOF

# .deb
if command -v dpkg-deb >/dev/null 2>&1; then
    DEB_NAME="eris_${VERSION}${SUFFIX}_amd64.deb"
    mkdir -p "$STAGE/DEBIAN"
    cat > "$STAGE/DEBIAN/control" <<EOF
Package: eris
Version: ${VERSION}
Section: sound
Priority: optional
Architecture: amd64
Maintainer: Charlie Dunne <charlie.dunne@gmail.com>
Description: eris — local music stem separator${MARKER}
 Fully local AI stem separation, analysis, and exports.
EOF
    dpkg-deb --build "$STAGE" "$DIST/$DEB_NAME"
    echo "== built $DIST/$DEB_NAME"
else
    echo "WARNING: dpkg-deb not available; .deb skipped" >&2
fi

# AppImage
APPIMAGETOOL="$(command -v appimagetool || true)"
if [ -z "$APPIMAGETOOL" ]; then
    echo "== downloading appimagetool"
    mkdir -p "$REPO_ROOT/tools"
    APPIMAGETOOL="$REPO_ROOT/tools/appimagetool"
    curl -fsSL -o "$APPIMAGETOOL" \
        "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage" \
        || { echo "WARNING: appimagetool download failed; AppImage skipped" >&2; APPIMAGETOOL=""; }
    [ -n "$APPIMAGETOOL" ] && chmod +x "$APPIMAGETOOL"
fi
if [ -n "$APPIMAGETOOL" ]; then
    APPDIR="$DIST/eris.AppDir"
    rm -rf "$APPDIR"
    mkdir -p "$APPDIR/usr/bin" "$APPDIR"
    cp "$BIN" "$APPDIR/usr/bin/eris"
    cp "$STAGE/usr/share/applications/eris.desktop" "$APPDIR/eris.desktop"
    cp "$STAGE/usr/share/icons/hicolor/256x256/apps/eris.png" "$APPDIR/eris.png"
    cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
SELF="$(dirname "$(readlink -f "$0")")"
exec "$SELF/usr/bin/eris" "$@"
EOF
    chmod +x "$APPDIR/AppRun"
    APPIMAGE_NAME="eris_${VERSION}${SUFFIX}_x86_64.AppImage"
    ARCH=x86_64 "$APPIMAGETOOL" --appimage-extract-and-run "$APPDIR" "$DIST/$APPIMAGE_NAME" >/dev/null 2>&1 \
        && echo "== built $DIST/$APPIMAGE_NAME" \
        || echo "WARNING: AppImage build failed" >&2
fi

echo "== hashing artifacts"
python3 scripts/hash_artifacts.py --dist "$DIST"
echo "== done${MARKER}"