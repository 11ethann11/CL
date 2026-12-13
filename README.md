# ClipBoardRS

**Application de bureau GUI** — presse-papiers local, open source, pour PC — inspirée d'[ORTU](https://ortu.abhijithpsubash.com). Rust + [Tauri](https://tauri.app) (webview natif, sans framework JS).

> ⚠️ Ce projet n'a pas été compilé dans l'environnement de développement utilisé pour l'écrire (sandbox nue, sans toolchain Rust). Le code a été vérifié statiquement (syntaxe JS/CSS/JSON), mais la compilation doit se faire sur votre machine — voir **Compilation**.

## Fonctionnalités

- **Capture automatique** du presse-papiers (thread dédié, 500 ms, désactivable via le bouton **Auto** dans la fenêtre).
- **Paramètres (⚙)** — panneau flottant sous la topbar : thème clair/sombre, **Pile de collage** (vue séparée), **Démarrage automatique au démarrage du PC**, statistiques.
- **Autostart** — ClipBoardRS peut se lancer automatiquement avec Windows (/macOS/Linux) : toggle **« Au démarrage du PC »** dans les Paramètres (plugin `tauri-plugin-autostart`).
- **Fenêtre personnalisée** — barre de titre propre (glissable, boutons Réduire/Fermer, pas de cadre natif) — entièrement stylable via `frontend/css/style.css`.
- **Boutons Auto + ⚙** collés en haut à droite — plus de place dessous.
- **Cache hors fenêtre** — cliquer à l'extérieur de la fenêtre → elle se cache (pas de sortie ; tray gère).
- **Popup type ORTU** — fenêtre compacte toujours au premier plan, masquée du taskbar ; **Win+V** affiche/masque la fenêtre — la fenêtre apparaît **au plus près du point où le texte est saisi** (recentrée sur le curseur, bornée à la zone de travail du moniteur) ; icône dans la barre des tâches (tray) : clic = afficher/masquer, menu = affichage / quitter ; fermer ou réduire la fenêtre ne l'**arrête pas** — elle se masque simplement et reste dans le tray.
- **Historique local** — chaque copie est enregistrée (timestamp, type, contenu) dans `~/.clipstack/`.
- **Auto-catégorisation** — URL, Couleur, Code, JSON, Shell, Chemin, Secrets, Texte. Les couleurs (hex `#rgb`/`#rgba`/`#rrggbb`/`#rrggbbaa`, fonctions `rgb()`/`hsl()`/`oklch()`/`hwb()`/`lab()`…) sont reconnues dès la capture et affichées avec une swatch colorée.
- **Recherche floue** — phrase exacte > sous-chaîne > sous-séquence, recherche multi-mots (tous les mots doivent matcher), bonus aux frontières de mots et à la récence ; épinglés prioritaires, navigation ↑/↓ + Entrée.
- **Masquage des secrets** — détection dès la première copie (tokens LLM, clés AWS/Google, GitHub PAT, Stripe, Slack, mots de passe/api_key/token), affichage masqué (`sk-abc…7890`), jamais en clair. **Secrets chiffrés au repos** (AES-256-GCM, clé locale générée dans `~/.clipstack/.key`). Copier un secret demande une confirmation explicite.
- **Pile de collage (paste stack)** — file FIFO : bouton **Coller le prochain** recopie **et colle directement** dans la fenêtre de saisie, la fenêtre se masque.
- **Images** — capture des images copiées (`arboard` → PNG in `contents/<id>.png`) avec thumbnail dans la liste, copier/coller (y compris direct dans la fenêtre de saisie) identique au texte.
- **Fichiers** — capture des fichiers copiés (chemin exact conservé dans `contents/<id>.txt`, kind `file`, preview = nom du fichier), copier via `set file_list` (les fichiers réels ne sont jamais supprimés).
- **HTML** — capture des copies formatées (`arboard` → `text/html`) : le code HTML brut est stocké dans `contents/<id>.txt`, preview = texte brut sans balises · recopié via `set html` (avec alternative texte) au collage. Un HTML dont le texte ressemble à un secret est traité comme un secret (chiffré, masqué).
- **Paste direct** — cliquer sur un clip (ou la 1ʳᵉ ligne sélectionnée) copie **et colle** son contenu dans l'endroit où vous saisiez du texte (fenêtre cachée, Ctrl+V envoyé sur Windows).
- **Search** — recherche multi-mots : sous-chaîne en priorité, bonus aux frontières de mots, épinglés prioritaires, navigation au clavier (↑/↓ + Entrée).
- **Snippets** — réutilisation de textes fréquents (ajout / copie / suppression).
- **Épinglage** — un clip épinglé ne sera jamais purgé.
- **Statistiques** — compteurs par type, affichés dans le panneau **Paramètres** (⚙).
- **Portable** — macOS, Windows, Linux (`pbpaste`/`pbcopy`, `wl-paste`/`xclip`, `powershell` + `clip`).
- **Local-only** — aucune télémétrie, aucune donnée ne sort de votre machine.

## Compilation

Prérequis : toolchain Rust (≥ 1.70). Windows : **WebView2 Runtime** (inclus par défaut sur Windows 11).

```bash
cd gui/src-tauri
cargo build --release
# Le binaire : gui/src-tauri/target/release/clipstack-gui (produit **ClipBoardRS**)
# (ou : cargo tauri build  → installeur .exe / .dmg / .deb)
```

Double-cliquez sur l'exe pour lancer la fenêtre.

## Installeur

L'installeur se compile avec le même pipeline que l'app : **Tauri CLI**.

Prérequis : CLI Tauri en mode global (`cargo install tauri-cli --locked`), puis :

```bash
# Scripts prêts à l'emploi (dépendent du scripter choisit)
./scripts/build-installer.sh      # macOS / Linux
./scripts/build-installer.ps1     # Windows (PowerShell)

# Ou directement :
cd gui/src-tauri
cargo tauri build
```

Sortie :

| Plateforme | Installeur | Dossier |
| --- | --- | --- |
| Windows | `ClipBoardRS_<version>_x64-setup.exe` (NSIS, Français/Anglais, installe pour l'utilisateur courant sans admin) | `target/release/bundle/nsis/` |
| macOS | `ClipBoardRS_<version>_<arch>.dmg` (.app inclus) | `target/release/bundle/dmg/` |
| Linux | `ClipBoardRS_<version>_<arch>.deb` | `target/release/bundle/deb/` |

**CI (GitHub Actions)** — `.github/workflows/installer.yml` construit les trois installeurs sur push d'un tag `v*` *(draft release créée automatiquement)* ou via le dispatch manuel de la fenêtre Actions : Windows (NSIS), macOS (DMG), Linux (deb). Voir les artefacts « Installateur » pour la version builde.

**Note** : `tauri.conf.json` + `tauri.windows.conf.json` / `tauri.macos.conf.json` / `tauri.linux.conf.json` (configs fusionnées — targets et options spécifiques par plateforme). Le NSIS Windows par défaut : `currentUser` (pas d'admin requis), bootstrapper WebView2 téléchargé au premier lancement.

**Si la fenêtre ne s'ouvre pas :** lancez l'exe directement — la GUI ne garde volontairement plus de fenêtre console (`windows_subsystem = "windows"`) ; les enfants spawn (PowerShell/clip.exe) sont lancés avec `CREATE_NO_WINDOW` pour ne pas re-créer une console à chaque appel ; les erreurs de démarrage sont tout de même écrites dans `~/.clipstack/gui-error.log` et affichées dans la fenêtre overlay.

## Utilisation

| Élément | Action |
| --- | --- |
| Barre de recherche | Filtrage en direct (flou sur le contenu) |
| Bouton **Auto** | Capture automatique ON/OFF |
| Bouton **⚙** | Ouvre le panneau Paramètres (thème, statistiques) |
| **Copier** (📋) | Recopie un clip dans le presse-papiers système |
| **Épingler** (☆/★) | Épingle un clip (jamais purgé) |
| **⇄** | Ajoute le clip à la pile de collage |
| **🗑** | Supprime un clip (confirmation) |
| **Paramètres (⚙)** | Ouvre le panneau Paramètres |
| **Pile de collage** | Dans les Paramètres → bouton **Pile de collage** → vue avec **Coller le prochain** / **Vider** |
| **Démarrage automatique** | Toggle **Au démarrage du PC** dans les Paramètres |
| **Snippets** | Création + gestion dans les Paramètres (bouton « Snippets ») ; l'affichage des chips reste dans la vue principale (uniquement s'il y en a) |
| **glisser-déposer** | Déposez du texte dans la fenêtre pour enregistrer un clip |
| **Diagnostics** | Détails du runtime (version, dossier, compteurs, backend) |

Tout est stocké dans `~/.clipstack/` :

```
history.log          # une ligne par entrée : id \x1f ts \x1f kind \x1f pinned \x1f preview
contents/<id>.txt    # contenu brut (texte, chemins des fichiers, HTML brut, ou payload chiffré si secret)
contents/<id>.png    # image capturée (PNG)
stack.queue          # file de collage (FIFO)
snippets/<nom>.txt   # snippets
search.db            # index FTS5 dérivé (régénéré paresseusement depuis history.log)
seq                  # compteur d'ids
gui-error.log        # log d'erreur au premier lancement (si échec)
```

## Architecture

| Module | Rôle |
| --- | --- |
| `src/lib.rs` | Cœur `clipstack` : `util`, `store`, `classify`, `search`, `index` (FTS5), `stack`, `snippets`, `secrets`, `clipboard` |
| `gui/src-tauri/` | Backend Tauri (commandes IPC + thread de capture automatique) |
| `frontend/` | Interface (HTML/CSS/JS statique, sans build step) — **style : `frontend/css/style.css` (tokens CSS variable en haut, sections claires, dark/light via `body[data-theme]`)** — refaire l'apparence = éditer ce fichier |

**Façons de faire planche à trac** :
- pas de JSON parsing (historique texte robuste) ;
- aucun raccourci global / popup (prévu : `rdev` + Tauri) ;
- `rusqlite` + FTS5 : index dérivé `search.db` (régénéré paresseusement) — `history.log` reste la source de vérité.
- secrets : AES-256-GCM au repos (`~/.clipstack/.key`), masquage à l'affichage, jamais indexés (exclus de `search.db`).

## Roadmap

- [x] Thème clair/sombre (persisté via localStorage)
- [x] Démarrage automatique au démarrage du PC (`tauri-plugin-autostart`, toggle dans les Paramètres)
- [x] Barre de titre personnalisée (glissable, Réduire/Fermer, pas de cadre natif)
- [x] Panneau Paramètres riche (thème, pile de collage, statistiques, autostart)
- [x] Icons SVG inline (remplace les emojis)
- [x] Fenêtre affichée au plus près du texte saisi (curseur) à l'appuie Win+V
- [x] Popup type ORTU — fenêtre compacte always-on-top + raccourci global Win+V (masquable/affichable)
- [x] Cryptage AES-256-GCM des secrets au repos (`aes-gcm` crate) — clé locale `~/.clipstack/.key` (600, Unix)
- [x] FTS5 (`rusqlite`) pour passer au-delà de 10^4 entrées — index dérivé paresseux (`search.db`), recherche en mémoire comme repli
- [x] Capture d'images/fichiers (`arboard`) — images via `arboard` + stockage PNG ; fichiers via `get/set file_list` (kind=`file`, preview = nom du fichier, jamais supprimés avec l'entrée)
- [x] Capture multi-format (texte/couleurs/HTML) — détection couleur (hex + fonctions colorimétriques) avec swatch, capture HTML (`arboard.get().html()`, contenu brut dans `contents/<id>.txt`, preview = texte dépouillé, recopié via `set html`)

## Légalité et crédits

ClipBoardRS est inspiré d'**ORTU** (MIT, par [Abhijith P Subash](https://github.com/abhijith-p-subash/ortu)) mais le code est original et indépendant.

## Licence

[MIT](./LICENSE)
