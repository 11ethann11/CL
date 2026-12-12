# Clipstack

Presse-papiers local, open source, pour PC — inspiré d'[ORTU](https://ortu.abhijithpsubash.com), mais écrit en Rust **sans dépendances** (std-only), entièrement local (aucune donnée ne sort de ta machine, aucun compte, aucune télémétrie).

> **Note d'honnêteté** : ce projet a été écrit dans une session dans laquelle aucun toolchain Rust n'était disponible (sandbox sans `crates.io` ni `static.rust-lang.org`). La logique de classification, de recherche floue, du store et du format des entrées a été validée et testée par simulation Python équivalente. Merci de compiler sur votre PC (`cargo build`) pour la confirmation finale — voir **Compilation** ci-dessous.

## Fonctionnalités

- **Historique local** — chaque copie du presse-papiers est enregistrée (timestamp, type, contenu) dans `~/.clipstack/`.
- **Auto-catégorisation** — URL, Code, JSON, Shell, Fichiers, Secrets, Texte.
- **Recherche floue** — sous-séquence gloutonne avec bonus substring, prefixe et récence (déterministe).
- **Masquage des secrets** — détection dès la première copie (tokens LLM, clés AWS/Google, GitHub PAT, Stripe, Slack, mots de passe/api_key/token) et affichage masqué (`sk-abc…7890`), jamais en clair. Révélation explicite via `reveal`.
- **Pile de collage (paste stack)** — file FIFO : `stack push <id>` … `stack next` recopie dans l'ordre.
- **Snippets** — réutilisation de textes fréquents : `snippets add my-snippet <contenu…>` et `snippets copy my-snippet`.
- **Épinglage** — un clip épinglé ne sera jamais purgé.
- **Rétention flexible** — `cleanup --age 30 --max-count 500` : purge âge + nombre, épinglées inviolables (comme ORTU).
- **Portable** — macOS, Windows, Linux : macOS `pbpaste`/`pbcopy`, Linux `wl-paste` (Wayland) ou `xclip` (X11), Windows PowerShell `Get-Clipboard` / `clip` (Windows 11+).
- **Zéro dépendance** — uniquement `std` : installe une fois, build en local sans réseau.

## Installation

### Prérequis

- Un toolchain Rust (≥ 1.70) — voir ci-dessous pour vérifier
  - `rustup` (recommandé) : `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`
  - ou `rustc` via votre gestionnaire de paquets
- Linux : `xclip` (X11) ou `wl-clipboard` (Wayland) — en l'absence d'un de ces deux outils, l'accès au presse-papiers sera désactivé avec un message d'aide clair :
  - Debian/Ubuntu : `sudo apt install xclip` (X11) ou `sudo apt install wl-clipboard` (Wayland)
  - macOS/Windows : aucune dépendance externe

### Compilation

```bash
git clone <ce dépôt>
cd clipstack
cargo build --release
# binaire : ./target/release/clipstack
```

Pour activer les tests unitaires :

```bash
cargo test
```

### Démarrage rapide

```bash
# Remplir avec des données fictives de démonstration
clipstack demo

# Surveiller le presse-papiers en direct
clipstack watch

# Dans un autre terminal :
clipstack list                # derniers 20 clips
clipstack search google       # recherche floue
clipstack secrets             # liste les secrets (masqués)
clipstack copy <id>           # recopie dans le presse-papiers
```

### Utilisation

```
clipstack watch                        # surveiller le presse-papiers en direct (Ctrl-C pour arrêter)
clipstack status                       # vue d'ensemble
clipstack list [--limit N] [--kind K] [--pinned]
clipstack search <requête> [--limit N]
clipstack show <id>
clipstack copy <id>
clipstack stack push <id>            # ajouter à la file
clipstack stack next                 # coller le 1er de la file et le retirer
clipstack stack show                 # voir la file
clipstack snippets list                # list des snippets
clipstack snippets add <nom> <contenu…>
clipstack snippets copy <nom>
clipstack secrets                     # secrets détectés (masqués)
clipstack reveal <id>                 # voir un secret en clair (avertissement)
clipstack stats                       # compteurs par type
clipstack cleanup --age 30 --max-count 500 # purge avec garde-fous
clipstack cleanup --dry-run           # simulation de la purge
```

Tout est stocké dans `~/.clipstack/` :

```
history.log          # une ligne par entrée : id \x1f ts \x1f kind \x1f pinned \x1f preview
contents/<id>.txt    # contenu brut
stack.queue          # file de collage (FIFO)
snippets/<nom>.txt
seq                  # compteur d'ids
```

## Architecture

| Module       | Rôle                                                     |
| ------------ | ------------------------------------------------------- |
| `main.rs`    | CLI, dispatch, points d'entrée                          |
| `clipboard.rs` | Lecture/écriture presse-papiers (pbpaste, wl-paste, xclip, PowerShell) |
| `store.rs`   | Historique (`history.log` + `contents/`), pin, purge    |
| `classify.rs` | Auto-catégorisation déterministe (secrets en priorité)  |
| `search.rs`  | Score fuzzy déterministe (substring > prefixe > sous-séquence) |
| `stack.rs`   | File de collage FIFO                                    |
| `snippets.rs` | Snippets réutilisables                                 |
| `secrets.rs` | Masquage affiché des secrets                            |
| `util.rs`    | Chemins, dates UTC (algorithmique civil-from-days), preview |

**Façons de faire planche à trac** :
- pas de JSON parsing (prévu : historique texte robuste) ;
- pas de curseur GUI (prévu : Tauri + popup style ORTU) ;
- pas de cryptage AES-256-GCM au repos (⚠️ les secrets sont détectés et masqués à l'affichage, mais le fichier `contents/<id>.txt` est en clair sur disque) ;
- aucun IPC global / raccourci global (prévu : `rdev` + Tauri).

## Roadmap (comme ORTU)

- [ ] GUI native (Tauri) avec popup + raccourcis globaux (`⌥+V`, `⌘+⇧+C`, etc.)
- [ ] Chiffrement AES-256-GCM des secrets au repos (`aes-gcm` crate)
- [ ] Recherche FTS5 (`rusqlite`) pour passer au-delà de 10^4 entrées
- [ ] Capture d'images/fichiers (`arboard` / `sety`?)
- [ ] Hotkeys réaffectables, snippets avec variables, file de rétention affinée

## Légalité et crédits

Clipstack est inspiré d'**ORTU** (MIT, par [Abhijith P Subash](https://github.com/abhijith-p-subash/ortu)) mais le code est original et indépendant. ORTU est un gestionnaire de presse-papiers open source pour PC (Tauri + Rust).

## Licence

[MIT](./LICENSE)
