#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

echo "==> 1. Building privileged helper (kernelbridge-repaird) in release mode..."
cargo build -p kb-repair-service --release

echo "==> 2. Building frontend and Tauri bundles (.deb, .rpm, .AppImage)..."
cd apps/desktop
npm run check
npx tauri build --bundles deb,rpm,appimage

echo "==> 3. Package artifacts generated in target/release/bundle/:"
find "$ROOT_DIR/target/release/bundle" -maxdepth 2 -type f \( -name "*.deb" -o -name "*.rpm" -o -name "*.AppImage" \) -print
