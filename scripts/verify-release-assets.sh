#!/usr/bin/env bash
# Verify that published Linux packages embed the frontend that was just built.
# This prevents a repeat of the v0.1.0 incident, where stale bundle artifacts
# from an earlier build were uploaded alongside the current source.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

DIST_INDEX="apps/desktop/dist/index.html"
if [[ ! -f "$DIST_INDEX" ]]; then
  echo "error: $DIST_INDEX is missing; run 'npm --prefix apps/desktop run build' first" >&2
  exit 1
fi

EXPECTED_JS="$(grep -oE 'index-[A-Za-z0-9_-]+\.js' "$DIST_INDEX" | head -n1)"
EXPECTED_CSS="$(grep -oE 'index-[A-Za-z0-9_-]+\.css' "$DIST_INDEX" | head -n1)"
if [[ -z "$EXPECTED_JS" || -z "$EXPECTED_CSS" ]]; then
  echo "error: could not read built asset names from $DIST_INDEX" >&2
  exit 1
fi

TMP_DIR="$(mktemp -d /tmp/kernelbridge-verify.XXXXXX)"
trap 'rm -rf "$TMP_DIR"' EXIT

verify_binary() {
  local label="$1"
  local binary="$2"
  if [[ ! -f "$binary" ]]; then
    echo "error: $label binary not found at $binary" >&2
    exit 1
  fi

  local embedded
  embedded="$(strings "$binary" | grep -oE 'index-[A-Za-z0-9_-]+\.(js|css)' | sort -u | tr '\n' ' ' || true)"
  if [[ "$embedded" != *"$EXPECTED_JS"* || "$embedded" != *"$EXPECTED_CSS"* ]]; then
    echo "error: $label embeds the wrong frontend." >&2
    echo "  expected: $EXPECTED_JS $EXPECTED_CSS" >&2
    echo "  found:    $embedded" >&2
    exit 1
  fi
  echo "ok: $label embeds $EXPECTED_JS and $EXPECTED_CSS"
}

APPIMAGE="$(ls -1 target/release/bundle/appimage/KernelBridge_*_amd64.AppImage 2>/dev/null | sort -V | tail -n1 || true)"
DEB="$(ls -1 target/release/bundle/deb/KernelBridge_*_amd64.deb 2>/dev/null | sort -V | tail -n1 || true)"
RPM="$(ls -1 target/release/bundle/rpm/KernelBridge-*-1.x86_64.rpm 2>/dev/null | sort -V | tail -n1 || true)"

if [[ -z "$APPIMAGE" || -z "$DEB" || -z "$RPM" ]]; then
  echo "error: expected .AppImage, .deb and .rpm bundles in target/release/bundle" >&2
  exit 1
fi

mkdir -p "$TMP_DIR/appimage"
(cd "$TMP_DIR/appimage" && "$ROOT_DIR/$APPIMAGE" --appimage-extract >/dev/null)
verify_binary "AppImage" "$TMP_DIR/appimage/squashfs-root/usr/bin/kernelbridge-desktop"

mkdir -p "$TMP_DIR/deb"
dpkg-deb -x "$DEB" "$TMP_DIR/deb"
verify_binary "deb" "$TMP_DIR/deb/usr/bin/kernelbridge-desktop"

mkdir -p "$TMP_DIR/rpm"
(cd "$TMP_DIR/rpm" && rpm2cpio "$ROOT_DIR/$RPM" | cpio -idm --quiet)
verify_binary "rpm" "$TMP_DIR/rpm/usr/bin/kernelbridge-desktop"

echo "All Linux packages embed the current frontend."
