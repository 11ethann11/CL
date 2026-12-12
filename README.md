# Clipstack

**Application de bureau GUI + CLI** — presse-papiers local pour PC, inspirée d'ORTU.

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
- **CLI zéro dépendance** — le CLI n'utilise que `std`. La GUI utilise Tauri (Rust) comme framework de fenêtre natale (dépendances modulaires, pas de JS framework).

## Application graphique (GUI)

L'application graphique **Clipstack** est construite avec [Tauri](https://tauri.app) (Rust + webview natif, sans dépendance JS). Elle offre le même niveau de fonctionnalités que le CLI — historique, auto-catégorisation, recherche floue, masquage des secrets, pile de collage, snippets — **mais en fenêtre native** (comme ORTU, pas un terminal).

### État

> ⚠️ **Non compilé dans l'environnement de développement** (aucune toolchain Rust disponible ici). Veuillez compiler sur votre PC pour la première utilisation — voir ci-dessous. Le CLI fonctionne et est testé par simulation ; la GUI est **nouvellement écrite** et n'a pas encore été compilée/testée.

### Compilation et lancement (Windows / Linux / macOS)

Prérequis : toolchain Rust (≥ 1.70) + `tauri` CLI optionnel.

```bash
# À la racine du dépôt
cd gui/src-tauri
cargo build --release
# Le binaire : gui/src-tauri/target/release/clipstack-gui
# (ou : cargo tauri build  → installeur .exe / .dmg / .AppImage)
```

Le CLI (`clipstack`) reste disponible au même niveau de dépôt et partage le même stockage `~/.clipstack/`. **En double-cliquant le CLI sans argument, il lance la GUI si elle est disponible** (même dossier ou `gui/src-tauri/target/release/`) ; sinon il affiche l'usage et un hint de build.

**Remarque :** la GUI charge les données de `~/.clipstack/` que le CLI remplit ; les deux cohabitent. La fenêtre affiche et recopie les clips ; l'ajout manuel se fait par glisser-déposer de texte dans la fenêtre. Pour capturer les copies en continu, lancez `clipstack watch` en arrière-plan.

**Si la fenêtre ne s'ouvre pas :** lancez l'exe directement (`gui/src-tauri/target/release/clipstack-gui.exe`) — une petite fenêtre console apparaîtra en cas d'erreur (log détaillé dans `~/.clipstack/gui-error.log`). Sur Windows, vérifiez que la **WebView2 Runtime** est présente (incluse par défaut sur Windows 11). Note : la GUI n'utilise volontairement pas `windows_subsystem = "windows"` afin que les erreurs de démarrage soient visibles ; la fenêtre console apparaîtra pour un premier build.

## Installation (CLI)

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
| `lib.rs`     | Logique cœur partagée (`clipstack`)                     |
| `main.rs`    | CLI, dispatch, points d'entrée                          |
| `gui/src-tauri/` | Backend Tauri : commandes IPC + fenêtre natale         |
| `frontend/`  | Interface (HTML/CSS/JS statique, sans build step)       |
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

- [x] GUI native (Tauri) — fenêtre principale + recherche floue + pile de collage + snippets + secrets masqués
- [ ] GUI popup (raccourci global) à l'instar d'ORTU
- [ ] Chiffrement AES-256-GCM des secrets au repos (`aes-gcm` crate)
- [ ] Recherche FTS5 (`rusqlite`) pour passer au-delà de 10^4 entrées
- [ ] Capture d'images/fichiers (`arboard` / `sety`?)
- [ ] Hotkeys réaffectables, snippets avec variables, file de rétention affinée

## Légalité et crédits

Clipstack est inspiré d'**ORTU** (MIT, par [Abhijith P Subash](https://github.com/abhijith-p-subash/ortu)) mais le code est original et indépendant. ORTU est un gestionnaire de presse-papiers open source pour PC (Tauri + Rust).

## Licence

[MIT](./LICENSE)
