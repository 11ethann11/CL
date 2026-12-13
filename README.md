# ClipBoardRS

Presse-papiers local pour PC — historique, recherche, épinglage, snippets, pile de collage. Rust + Tauri (webview natif, sans framework JS).

## Fonctionnalités

- Capture automatique du presse-papiers : texte, images, fichiers, couleurs, HTML
- Auto-catégorisation (URL, couleur, code, JSON, shell, chemin, secret, texte)
- Secrets chiffrés au repos (AES-256-GCM), masqués à l'affichage, jamais indexés
- Recherche plein-texte (FTS5) avec repli en mémoire
- Snippets, épinglage, pile de collage, stats, autostart, fenêtre personnalisée, **Win+V**
- Local-only — aucune télémétrie

## Compilation

Prérequis : toolchain Rust ≥ 1.70 (Windows : **WebView2 Runtime**).

```bash
cd gui/src-tauri
cargo build --release
```

## Installeur

```bash
# Windows
.\scripts\build-installer.ps1

# macOS / Linux
./scripts/build-installer.sh
```

ou `cd gui/src-tauri && cargo tauri build` — les installeurs se trouvent dans `target/release/bundle/` (NSIS `.exe` / `.dmg` / `.deb`).

CI : `.github/workflows/installer.yml` construit les trois installeurs sur push d'un tag `v*` (+ draft release automatique).

## Utilisation

Win+V affiche/masque la fenêtre. Tout est stocké dans `~/.clipstack/` (`history.log`, `contents/<id>.txt|png`, `search.db`, `stack.queue`, `snippets/`, `seq`, `gui-error.log`).

## Architecture

| Module | Rôle |
| --- | --- |
| `src/lib.rs` | cœur `clipstack` (store, classify, search, index FTS5, stack, snippets, secrets, clipboard, util) |
| `gui/src-tauri/` | backend Tauri (IPC + thread de capture) |
| `frontend/` | interface statique (HTML/CSS/JS, sans build step) |

## Licence

[PolyForm Noncommercial](./LICENCE)
