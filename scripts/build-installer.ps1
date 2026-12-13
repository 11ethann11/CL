# Construit l'installeur ClipBoardRS (Windows).
# Prérequis : toolchain Rust (https://rustup.rs) + Tauri CLI (cargo install tauri-cli --locked)
$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $PSScriptRoot
$tauriDir = Join-Path $scriptDir "gui\src-tauri"

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
  Write-Error "cargo introuvable — installez Rust (https://rustup.rs) puis relancez."
  exit 1
}

Set-Location $tauriDir
cargo tauri build

Write-Host ""
Write-Host "--- Installeur (dossier de sortie):"
Get-ChildItem -Path (Join-Path $tauriDir "target\release\bundle") -Recurse -File -ErrorAction SilentlyContinue |
  Where-Object { $_.Extension -match '\.(exe|msi|dmg|deb|AppImage)$' -or $_.Name -match '\.app$' } |
  ForEach-Object { $_.FullName }
