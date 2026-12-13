#!/usr/bin/env bash
# Construit l'installeur ClipBoardRS (macOS / Linux).
# Prérequis : toolchain Rust (https://rustup.rs) + Tauri CLI (cargo install tauri-cli --locked)
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TAURI_DIR="${SCRIPT_DIR}/../gui/src-tauri"

if ! command -v cargo >/dev/null 2>&1; then
  echo "cargo introuvable — installez Rust (https://rustup.rs) puis relancez." >&2
  exit 1
fi

cd "${TAURI_DIR}"
cargo tauri build

echo
echo "--- Installeur (dossier de sortie):"
find "${TAURI_DIR}/target/release/bundle" -maxdepth 2 -type f \( -name "*.dmg" -o -name "*.app" -o -name "*.deb" -o -name "*.AppImage" -o -name "*.exe" \) 2>/dev/null || true
