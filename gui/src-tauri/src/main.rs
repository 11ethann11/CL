#![windows_subsystem = "windows"]

//! ClipBoardRS GUI — backend Tauri (Windows / Linux / macOS).
//!
//! Thin IPC commands over the shared `clipstack` core.
//! The frontend is plain HTML/JS (no build step). Secrets are masked
//! both in list previews and in content — never shown in the GUI.

// NOTE: no console window on Windows — the GUI stays a clean app.
// Startup errors are still logged to ~/.clipstack/gui-error.log (and shown
// in the frontend overlay) rather than flashing a console.

use tauri::Emitter;
use tauri::Manager;
use clipstack::{classify, clipboard, index as fs_index, snippets, search, stack as paste_stack, store, util};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::*;
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};
#[cfg(windows)]
use windows::Win32::Foundation::HWND;

/// Capture automatique du presse-papiers (thread dédié, désactivable via la GUI).
static CAPTURE_ENABLED: AtomicBool = AtomicBool::new(true);

/// Fenêtre au premier plan au moment de l'affichage (avant qu'elle ne perde
/// le focus) — utilisée pour coller directement dans l'endroit où l'utilisateur
/// saisissait du texte (Windows uniquement).
#[cfg(windows)]
static PREVIOUS_WINDOW: Mutex<isize> = Mutex::new(0);

/// Contenus écrits par l'app elle-même — évitent que la capture ne
/// ré-archive immédiatement le même contenu (doublon).
static WRITTEN_TEXT: Mutex<Option<String>> = Mutex::new(None);
static WRITTEN_IMAGE: Mutex<Option<Vec<u8>>> = Mutex::new(None);
static WRITTEN_FILES: Mutex<Option<Vec<PathBuf>>> = Mutex::new(None);
static WRITTEN_HTML: Mutex<Option<String>> = Mutex::new(None);

#[derive(Serialize, Clone)]
struct EntryDto {
    id: String,
    ts_human: String,
    kind: String,
    pinned: bool,
    preview: String,
}

impl From<&store::Entry> for EntryDto {
    fn from(e: &store::Entry) -> Self {
        let preview = if e.kind == "secret" {
            util::mask_secret(&e.preview)
        } else {
            e.preview.clone()
        };
        EntryDto {
            id: e.id.clone(),
            ts_human: util::fmt_datetime(e.ts),
            kind: e.kind.clone(),
            pinned: e.pinned,
            preview,
        }
    }
}

fn to_err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// Encoder base64 sans dépendance (alphabet standard, padding inclus).
fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut chunk = bytes.chunks(3);
    for c in &mut chunk {
        let mut n = 0u32;
        let mut remaining = 0;
        for (i, &b) in c.iter().enumerate() {
            n |= (b as u32) << (16 - i * 8);
            remaining += 1;
        }
        match remaining {
            1 => {
                out.push(ALPHABET[(n >> 18) as usize & 0x3F] as char);
                out.push(ALPHABET[(n >> 12) as usize & 0x3F] as char);
                out.push('=');
                out.push('=');
            }
            2 => {
                out.push(ALPHABET[(n >> 18) as usize & 0x3F] as char);
                out.push(ALPHABET[(n >> 12) as usize & 0x3F] as char);
                out.push(ALPHABET[(n >> 6) as usize & 0x3F] as char);
                out.push('=');
            }
            _ => {
                out.push(ALPHABET[(n >> 18) as usize & 0x3F] as char);
                out.push(ALPHABET[(n >> 12) as usize & 0x3F] as char);
                out.push(ALPHABET[(n >> 6) as usize & 0x3F] as char);
                out.push(ALPHABET[n as usize & 0x3F] as char);
            }
        }
    }
    out
}

/// Liste les entrées (masqués si secret), du plus récent au plus ancien.
#[tauri::command]
fn list_entries(limit: Option<usize>, kind: Option<String>, pinned: Option<bool>) -> Vec<EntryDto> {
    let entries = store::load_entries().unwrap_or_default();
    let limit = limit.unwrap_or(50).min(200);
    let kind_filter = kind.unwrap_or_default();
    let pinned_only = pinned.unwrap_or(false);
    let mut entries: Vec<&store::Entry> = entries
        .iter()
        .filter(|e| !pinned_only || e.pinned)
        .filter(|e| kind_filter.is_empty() || e.kind == kind_filter)
        .collect();
    // Épinglés d'abord, puis les plus récents
    entries.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| b.ts.cmp(&a.ts))
    });
    entries
        .into_iter()
        .take(limit)
        .map(|e| EntryDto::from(e))
        .collect()
}

/// Recherche floue sur les entrées (mêmes règles que le moteur partagé).
/// Chemin indexé FTS5 (pré-filtrage) + notation finale in-process ;
/// repli sur la recherche en mémoire si la base est indisponible.
#[tauri::command]
fn search_entries(query: String, limit: Option<usize>) -> Vec<EntryDto> {
    let now = util::now_unix();
    let limit = limit.unwrap_or(30);

    // Chemin indexé : le MATCH FTS5 filtre les candidats (léger : ~200 max),
    // on note/ordonne par le scorer fuzzy existant, puis on construit les DTO
    // directement — pas de relecture du disque pour chaque candidat.
    // Si rien ne matche (query court ou fuzzy exotique), repli en mémoire
    // pour ne rien perdre (et couvrir les secrets, jamais indexés).
    if let Ok(matches) = fs_index::query(&query, 200) {
        let mut scored: Vec<(&fs_index::IndexEntry, i32)> = matches
            .iter()
            .filter_map(|m| {
                let age = (now - m.ts).max(0) as u32 / 86400;
                let base = search::fuzzy_score(&query, &m.preview, age)?;
                let s = base + if m.pinned { 60 } else { 0 };
                Some((m, s))
            })
            .collect();
        scored.sort_by(|a, b| b.1.cmp(&a.1));
        if !scored.is_empty() {
            return scored
                .into_iter()
                .take(limit)
                .map(|(m, _)| EntryDto {
                    id: m.id.clone(),
                    ts_human: util::fmt_datetime(m.ts),
                    kind: m.kind.clone(),
                    pinned: m.pinned,
                    preview: m.preview.clone(),
                })
                .collect();
        }
    }

    // Repli : recherche en mémoire (ancien comportement).
    let entries = store::load_entries().unwrap_or_default();
    let mut scored: Vec<(&store::Entry, i32)> = entries
        .iter()
        .filter_map(|e| {
            let age = (now - e.ts).max(0) as u32 / 86400;
            let base = search::fuzzy_score(&query, &e.preview, age)?;
            let s = base + if e.pinned { 60 } else { 0 };
            Some((e, s))
        })
        .collect();
    scored.sort_by(|a, b| b.1.cmp(&a.1));
    scored
        .into_iter()
        .take(limit)
        .map(|(e, _)| EntryDto::from(e))
        .collect()
}

/// Renvoie le contenu de l'entrée. Les secrets sont masqués (toujours).
/// Les entrées image rendent une empreinte lisible (pas le binaire).
#[tauri::command]
fn get_content(id: String) -> String {
    if let Ok(entries) = store::load_entries() {
        if let Some(e) = entries.iter().find(|e| e.id == id) {
            if e.kind == "image" {
                return format!("Image ({})", e.preview);
            } else if e.kind == "file" {
                return format!("Fichier ({})", e.preview);
            } else if e.kind == "html" {
                return format!("HTML ({})", e.preview);
            }
        }
    }
    if let Ok(content) = store::get_content(&id) {
        if let Ok(entries) = store::load_entries() {
            if let Some(e) = entries.iter().find(|e| e.id == id) {
                if e.kind == "secret" {
                    return util::mask_secret(&content);
                }
            }
        }
        content
    } else {
        String::new()
    }
}

/// Recopie l'entrée (texte ou image) dans le presse-papiers système.
#[tauri::command]
fn copy_entry(id: String) -> Result<(), String> {
    let entries = store::load_entries().map_err(to_err)?;
    let entry = entries
        .iter()
        .find(|e| e.id == id)
        .ok_or_else(|| format!("entrée « {} » introuvable", id))?;
    if entry.kind == "image" {
        let (bytes, _) = store::get_image(&entry.id).map_err(to_err)?;
        clipboard::write_image(&bytes).map_err(to_err)?;
        *WRITTEN_IMAGE.lock().unwrap() = Some(bytes);
        *WRITTEN_TEXT.lock().unwrap() = None;
        *WRITTEN_FILES.lock().unwrap() = None;
        *WRITTEN_HTML.lock().unwrap() = None;
    } else if entry.kind == "html" {
        let content = store::get_content(&entry.id).map_err(to_err)?;
        let alt = util::strip_html_tags(&content);
        clipboard::write_html(&content, Some(&alt)).map_err(to_err)?;
        *WRITTEN_HTML.lock().unwrap() = Some(content);
        *WRITTEN_TEXT.lock().unwrap() = None;
        *WRITTEN_IMAGE.lock().unwrap() = None;
        *WRITTEN_FILES.lock().unwrap() = None;
    } else if entry.kind == "file" {
        let paths = store::get_files(&entry.id).map_err(to_err)?;
        clipboard::write_files(&paths).map_err(to_err)?;
        *WRITTEN_FILES.lock().unwrap() = Some(paths);
        *WRITTEN_TEXT.lock().unwrap() = None;
        *WRITTEN_IMAGE.lock().unwrap() = None;
        *WRITTEN_HTML.lock().unwrap() = None;
    } else {
        let content = store::get_content(&entry.id).map_err(to_err)?;
        clipboard::write_clipboard(&content).map_err(to_err)?;
        *WRITTEN_TEXT.lock().unwrap() = Some(content);
        *WRITTEN_IMAGE.lock().unwrap() = None;
        *WRITTEN_FILES.lock().unwrap() = None;
        *WRITTEN_HTML.lock().unwrap() = None;
    }
    Ok(())
}

/// Copie puis **colle directement** le contenu (Windows) : la fenêtre se
/// cache, on revient dans la fenêtre où l'utilisateur saisissait du texte,
/// puis Ctrl+V est simulé. L'appel échoue de façon silencieuse sur les
/// autres plateformes (copie simple, fenêtre masquée).
#[cfg(windows)]
fn paste_into_foreground_window(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    // HWND wraps a *mut core::ffi::c_void (wrapper types)
    let hwnd = HWND(hwnd as *mut core::ffi::c_void);
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
    // Laissez la fenêtre prendre le focus avant de simuler Ctrl+V
    std::thread::sleep(std::time::Duration::from_millis(80));
    let key_event = |vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let inputs = vec![
        key_event(VK_CONTROL, KEYBD_EVENT_FLAGS(0)),
        key_event(VK_V, KEYBD_EVENT_FLAGS(0)),
        key_event(VK_V, KEYEVENTF_KEYUP),
        key_event(VK_CONTROL, KEYEVENTF_KEYUP),
    ];
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

/// Copie + colle directement dans la fenêtre de saisie (text ou image).
fn paste_entry_content(app: &tauri::AppHandle, id: &str) -> Result<(), String> {
    let entries = store::load_entries().map_err(to_err)?;
    let entry = entries
        .iter()
        .find(|e| e.id == id)
        .ok_or_else(|| format!("entrée « {} » introuvable", id))?;

    if entry.kind == "image" {
        let (bytes, _mime) = store::get_image(&entry.id).map_err(to_err)?;
        clipboard::write_image(&bytes).map_err(to_err)?;
        *WRITTEN_IMAGE.lock().unwrap() = Some(bytes);
        *WRITTEN_TEXT.lock().unwrap() = None;
        *WRITTEN_FILES.lock().unwrap() = None;
        *WRITTEN_HTML.lock().unwrap() = None;
    } else if entry.kind == "html" {
        let content = store::get_content(&entry.id).map_err(to_err)?;
        let alt = util::strip_html_tags(&content);
        clipboard::write_html(&content, Some(&alt)).map_err(to_err)?;
        *WRITTEN_HTML.lock().unwrap() = Some(content);
        *WRITTEN_TEXT.lock().unwrap() = None;
        *WRITTEN_IMAGE.lock().unwrap() = None;
        *WRITTEN_FILES.lock().unwrap() = None;
    } else if entry.kind == "file" {
        let paths = store::get_files(&entry.id).map_err(to_err)?;
        clipboard::write_files(&paths).map_err(to_err)?;
        *WRITTEN_FILES.lock().unwrap() = Some(paths);
        *WRITTEN_TEXT.lock().unwrap() = None;
        *WRITTEN_IMAGE.lock().unwrap() = None;
        *WRITTEN_HTML.lock().unwrap() = None;
    } else {
        let content = store::get_content(&entry.id).map_err(to_err)?;
        clipboard::write_clipboard(&content).map_err(to_err)?;
        *WRITTEN_TEXT.lock().unwrap() = Some(content);
        *WRITTEN_IMAGE.lock().unwrap() = None;
        *WRITTEN_FILES.lock().unwrap() = None;
        *WRITTEN_HTML.lock().unwrap() = None;
    }

    // Cache la fenêtre (la fenêtre de saisie redevient active)
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }

    // Paste direct dans la fenêtre où il saisissait
    #[cfg(windows)]
    {
        let prev = *PREVIOUS_WINDOW.lock().unwrap();
        paste_into_foreground_window(prev);
    }
    Ok(())
}

/// Recopie l'entrée (texte ou image) dans le presse-papiers et **colle** dans la fenêtre de saisie.
#[tauri::command]
fn copy_and_paste(id: String, app: tauri::AppHandle) -> Result<(), String> {
    paste_entry_content(&app, &id)
}

/// Recopie le snippet dans le presse-papiers et **colle** dans la fenêtre de saisie.
#[tauri::command]
fn snippet_and_paste(name: String, app: tauri::AppHandle) -> Result<(), String> {
    let content = snippets::get_snippet(&name)
        .map_err(to_err)?
        .ok_or_else(|| format!("snippet « {} » introuvable", name))?;
    clipboard::write_clipboard(&content).map_err(to_err)?;
    *WRITTEN_TEXT.lock().unwrap() = Some(content);
    *WRITTEN_IMAGE.lock().unwrap() = None;
    *WRITTEN_FILES.lock().unwrap() = None;
    *WRITTEN_HTML.lock().unwrap() = None;
    // Cache la fenêtre (la fenêtre de saisie redevient active)
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    #[cfg(windows)]
    {
        let prev = *PREVIOUS_WINDOW.lock().unwrap();
        paste_into_foreground_window(prev);
    }
    Ok(())
}

/// Bascule l'état épinglé d'une entrée.
#[tauri::command]
fn toggle_pin(id: String) -> Result<bool, String> {
    let entries = store::load_entries().map_err(to_err)?;
    let idx = store::find_index(&entries, &id)?;
    let new_pinned = !entries[idx].pinned;
    store::set_pin(&id, new_pinned).map_err(to_err)?;
    Ok(new_pinned)
}

/// Supprime une entrée (confirmation faite côté frontend).
#[tauri::command]
fn delete_entry(id: String) -> Result<(), String> {
    store::delete_entry(&id).map_err(to_err)?;
    Ok(())
}

/// Ajoute un clip à la pile de collage (FIFO).
#[tauri::command]
fn push_to_stack(id: String) -> Result<usize, String> {
    paste_stack::push_stack(&id).map_err(to_err)?;
    paste_stack::stack_len().map_err(to_err)
}

/// Colle le premier clip de la file (dans l'ordre) et le retire —
/// comportement « paste stack » d'ORTU (texte ou image).
#[tauri::command]
fn stack_next() -> Result<Option<String>, String> {
    let id = paste_stack::pop_stack().map_err(to_err)?;
    if let Some(ref id) = id {
        let entries = store::load_entries().map_err(to_err)?;
        if let Some(e) = entries.iter().find(|e| e.id == *id) {
            if e.kind == "image" {
                let (bytes, _) = store::get_image(id).map_err(to_err)?;
                clipboard::write_image(&bytes).map_err(to_err)?;
                *WRITTEN_IMAGE.lock().unwrap() = Some(bytes);
                *WRITTEN_TEXT.lock().unwrap() = None;
                *WRITTEN_FILES.lock().unwrap() = None;
                *WRITTEN_HTML.lock().unwrap() = None;
            } else if e.kind == "html" {
                let content = store::get_content(id).map_err(to_err)?;
                let alt = util::strip_html_tags(&content);
                clipboard::write_html(&content, Some(&alt)).map_err(to_err)?;
                *WRITTEN_HTML.lock().unwrap() = Some(content);
                *WRITTEN_TEXT.lock().unwrap() = None;
                *WRITTEN_IMAGE.lock().unwrap() = None;
                *WRITTEN_FILES.lock().unwrap() = None;
            } else if e.kind == "file" {
                let paths = store::get_files(id).map_err(to_err)?;
                clipboard::write_files(&paths).map_err(to_err)?;
                *WRITTEN_FILES.lock().unwrap() = Some(paths);
                *WRITTEN_TEXT.lock().unwrap() = None;
                *WRITTEN_IMAGE.lock().unwrap() = None;
                *WRITTEN_HTML.lock().unwrap() = None;
            } else {
                let content = store::get_content(id).map_err(to_err)?;
                clipboard::write_clipboard(&content).map_err(to_err)?;
                *WRITTEN_TEXT.lock().unwrap() = Some(content);
                *WRITTEN_IMAGE.lock().unwrap() = None;
                *WRITTEN_FILES.lock().unwrap() = None;
                *WRITTEN_HTML.lock().unwrap() = None;
            }
        }
    }
    Ok(id)
}

/// Retire le prochain clip de la file et le colle **dans la fenêtre de saisie**
/// (comportement paste-stack d'ORTU, paste direct + fenêtre masquée).
#[tauri::command]
fn stack_paste_next(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let id = paste_stack::pop_stack().map_err(to_err)?;
    if let Some(ref id) = id {
        paste_entry_content(&app, id)?;
    }
    Ok(id)
}

/// Liste les ids de la pile (dans l'ordre).
#[tauri::command]
fn list_stack() -> Result<Vec<String>, String> {
    paste_stack::list_queue().map_err(to_err)
}

/// Vide la pile de collage.
#[tauri::command]
fn clear_stack() -> Result<(), String> {
    paste_stack::clear_stack().map_err(to_err)
}

#[derive(Serialize)]
struct StatsDto {
    total: usize,
    pinned: usize,
    secrets: usize,
    by_kind: Vec<(String, usize)>,
}

/// Statistiques (nombre d'entrées, épinglées, secrets, par type).
#[tauri::command]
fn stats() -> StatsDto {
    let entries = store::load_entries().unwrap_or_default();
    let total = entries.len();
    let pinned = entries.iter().filter(|e| e.pinned).count();
    let secrets = entries.iter().filter(|e| e.kind == "secret").count();
    let mut by_kind: BTreeMap<String, usize> = BTreeMap::new();
    for e in &entries {
        *by_kind.entry(e.kind.clone()).or_insert(0) += 1;
    }
    StatsDto {
        total,
        pinned,
        secrets,
        by_kind: by_kind.into_iter().collect::<Vec<(String, usize)>>(),
    }
}

/// Raccourci global : Win+V affiche/masque la fenêtre (popup type ORTU).
/// Affiche la fenêtre au plus près du point où le texte est saisi (le curseur
/// de la souris) : recentre la fenêtre sur le curseur, bornée aux limites de la
/// zone de travail du moniteur courant. Si la position du curseur ou du moniteur
/// ne peut pas être trouvée, affiche simplement la fenêtre (repli).
#[cfg(desktop)]
fn show_near_cursor(w: &tauri::WebviewWindow) {
    // Capture la fenêtre au premier plan AVANT qu'elle ne perde le focus —
    // utilisée par le collage direct (`copy_and_paste`).
    #[cfg(windows)]
    {
        let hwnd = unsafe { GetForegroundWindow() }.0 as isize;
        if hwnd != 0 {
            *PREVIOUS_WINDOW.lock().unwrap() = hwnd;
        }
    }

    let cursor_pos = w.cursor_position().ok();
    if let Some(cursor) = cursor_pos {
        if let Some(monitor) = w.current_monitor().ok().flatten() {
            // Taille physique de la fenêtre (ratio ≠ 1 entre logique et physique
            // sur certains écrans : on utilise la taille physique comme la position).
            let (win_w, win_h) = w
                .outer_size()
                .map(|s| (s.width as i32, s.height as i32))
                .unwrap_or((470, 580));

            // Zone de travail (pas tout l'écran : garde à l'écart des docks/barre des tâches).
            let area = monitor.work_area();
            let min_x = area.position.x;
            let min_y = area.position.y;
            let max_x = (min_x + area.size.width as i32 - win_w).max(min_x);
            let max_y = (min_y + area.size.height as i32 - win_h).max(min_y);

            // Centre la fenêtre sur le curseur.
            let mut x = cursor.x as i32 - win_w / 2;
            let mut y = cursor.y as i32 - win_h / 2;
            x = x.clamp(min_x, max_x);
            y = y.clamp(min_y, max_y);

            let _ = w.set_position(tauri::Position::Physical(tauri::PhysicalPosition {
                x,
                y,
            }));
        }
    }

    let _ = w.show();
    let _ = w.set_focus();
}

/// Crée l'icône de la barre des tâches (tray) : clic = afficher/masquer,
/// menu = Afficher + Quitter. Quand la fenêtre se ferme ou se réduit, elle se
/// cache seulement — l'application reste active dans le tray.
#[cfg(desktop)]
fn setup_tray(app: &mut tauri::App) -> tauri::Result<()> {
    use tauri::include_image;
    use tauri::menu::MenuBuilder;
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let icon = include_image!("icons/icon.png");

    let menu = MenuBuilder::new(app)
        .text("show", "Afficher")
        .text("quit", "Quitter")
        .build()?;

    let app_handle = app.handle().clone();

    TrayIconBuilder::new()
        .tooltip("ClipBoardRS — Win+V pour l'afficher")
        .icon(icon)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| {
            if event.id().as_ref() == "quit" {
                app.exit(0);
            } else if event.id().as_ref() == "show" {
                if let Some(w) = app.get_webview_window("main") {
                    show_near_cursor(&w);
                }
            }
        })
        .on_tray_icon_event(|_tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Down,
                ..
            } = event
            {
                if let Some(w) = _tray.app_handle().get_webview_window("main") {
                    if w.is_visible().unwrap_or(false) {
                        let _ = w.hide();
                    } else {
                        show_near_cursor(&w);
                    }
                }
            }
        })
        .build(app)?;

    // Capture la fermeture (Alt+F4, bouton OS…) ET le clic hors de la fenêtre
    // → on cache au lieu de quitter. La fenêtre reste dans le tray.
    if let Some(w) = app.get_webview_window("main") {
        let app_handle = app_handle.clone();
        w.on_window_event(move |event| {
            let hide = match event {
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    true
                }
                tauri::WindowEvent::Focused(false) => true,
                _ => false,
            };
            if hide {
                if let Some(w) = app_handle.get_webview_window("main") {
                    let _ = w.hide();
                }
            }
        });
    }

    Ok(())
}

#[cfg(not(desktop))]
fn setup_tray(_app: &mut tauri::App) -> tauri::Result<()> {
    Ok(())
}

#[cfg(desktop)]
fn setup_global_shortcut(app: &mut tauri::App) -> tauri::Result<()> {
    use tauri::Manager;
    use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

    let handle = app.handle().clone();
    let shortcut = Shortcut::new(Some(Modifiers::SUPER), Code::KeyV);

    app.handle().plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(move |app, shortcut, event| {
                if shortcut.matches(Modifiers::SUPER, Code::KeyV) && event.state == ShortcutState::Pressed {
                    if let Some(w) = app.get_webview_window("main") {
                        if w.is_visible().unwrap_or(true) {
                            let _ = w.hide();
                        } else {
                            show_near_cursor(&w);
                        }
                    }
                }
            })
            .build(),
    )?;

    if let Err(e) = handle.global_shortcut().register(shortcut) {
        eprintln!("ClipBoardRS : raccourci Win+V non enregistré ({}) — l'app tourne quand même", e);
    }
    Ok(())
}

#[cfg(not(desktop))]
fn setup_global_shortcut(_app: &mut tauri::App) -> tauri::Result<()> {
    Ok(())
}

/// Thread de capture : lit le presse-papiers toutes les 500ms, archive les
/// copies (classifiées + masquées) et notifie la GUI via l'événement
/// `clip_captured`.
const MAX_IMAGE_BYTES: usize = 25 * 1024 * 1024;

fn start_watcher(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let mut last_text: Option<String> = None;
        let mut last_image: Option<Vec<u8>> = None;
        let mut last_files: Option<Vec<PathBuf>> = None;
        let mut last_html: Option<String> = None;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(500));
            if !CAPTURE_ENABLED.load(Ordering::SeqCst) {
                continue;
            }

            // Contenu écrit par l'app elle-même (paste direct) — pas de ré-archive.
            let just_text = WRITTEN_TEXT.lock().unwrap().clone();
            let just_image = WRITTEN_IMAGE.lock().unwrap().clone();
            let just_files = WRITTEN_FILES.lock().unwrap().clone();
            let just_html = WRITTEN_HTML.lock().unwrap().clone();

            // 0) HTML — priorité si présent (copie formatée : la version
            // HTML est fidèle). Une fois l'HTML archivé, on continue.
            let html = match clipboard::read_html() {
                Ok(Some(h)) => Some(h),
                Ok(None) => None,
                Err(_) => None,
            };
            if let Some(h) = html {
                if !h.trim().is_empty() {
                    if let Some(j) = &just_html {
                        if h == *j {
                            WRITTEN_HTML.lock().unwrap().take();
                            last_html = Some(h);
                            last_text = None;
                            last_image = None;
                            last_files = None;
                            continue;
                        }
                    }
                    if last_html.as_deref() != Some(h.as_str()) {
                        if store::add_html_entry(&h).is_ok() {
                            last_html = Some(h.clone());
                            last_text = None;
                            last_image = None;
                            last_files = None;
                            let _ = app.emit("clip_captured", ());
                        }
                    }
                    continue;
                }
            }

            // 1) Texte — priorité s'il existe et est utile.
            let text = match clipboard::read_clipboard() {
                Ok(Some(t)) => Some(t),
                _ => None,
            };
            if let Some(t) = text {
                if !t.trim().is_empty() && t.chars().count() >= 2 {
                    if let Some(j) = &just_text {
                        if t == *j {
                            WRITTEN_TEXT.lock().unwrap().take();
                            last_text = Some(t);
                            last_image = None;
                            last_files = None;
                            last_html = None;
                            continue;
                        }
                    }
                    if last_text.as_deref() != Some(t.as_str()) {
                        let kind = classify::classify(&t).as_str().to_string();
                        if store::add_entry(&kind, &t).is_ok() {
                            last_text = Some(t.clone());
                            last_image = None;
                            last_files = None;
                            last_html = None;
                            let _ = app.emit("clip_captured", ());
                        }
                    }
                    continue;
                }
                // Texte vide ou trop court — on passe à la vérification image.
            }

            // 2) Image (PNG, ≤ MAX_IMAGE_BYTES)
            let image = match clipboard::read_image() {
                Ok(Some(bytes)) => Some(bytes),
                Ok(None) => None,
                Err(_) => None,
            };
            if let Some(bytes) = image {
                if bytes.len() >= 16 && bytes.len() <= MAX_IMAGE_BYTES {
                    if let Some(j) = &just_image {
                        if bytes == *j {
                            WRITTEN_IMAGE.lock().unwrap().take();
                            last_image = Some(bytes);
                            last_text = None;
                            last_files = None;
                            last_html = None;
                            continue;
                        }
                    }
                    if last_image.as_deref() == Some(bytes.as_slice()) {
                        continue;
                    }
                    if store::add_image_entry(&bytes).is_ok() {
                        last_image = Some(bytes);
                        last_text = None;
                        last_files = None;
                        last_html = None;
                        let _ = app.emit("clip_captured", ());
                    }
                    continue;
                }
            }

            // 3) Fichiers (arboard file_list)
            let files = match clipboard::read_files() {
                Ok(f) => f,
                Err(_) => Vec::new(),
            };
            if !files.is_empty() {
                if let Some(j) = &just_files {
                    if files == *j {
                        WRITTEN_FILES.lock().unwrap().take();
                        last_files = Some(files);
                        last_text = None;
                        last_image = None;
                        last_html = None;
                        continue;
                    }
                }
                if last_files.as_deref() == Some(files.as_slice()) {
                    continue;
                }
                if store::add_file_entry(&files).is_ok() {
                    last_files = Some(files);
                    last_text = None;
                    last_image = None;
                    last_html = None;
                    let _ = app.emit("clip_captured", ());
                }
            }
        }
    });
}

/// Capture automatique activée / désactivée depuis la GUI.
#[tauri::command]
fn set_capture(enabled: bool) -> bool {
    CAPTURE_ENABLED.store(enabled, Ordering::SeqCst);
    enabled
}

/// État courant de la capture automatique.
#[tauri::command]
fn capture_status() -> bool {
    CAPTURE_ENABLED.load(Ordering::SeqCst)
}

#[derive(Serialize)]
struct Diagnostics {
    version: String,
    data_dir: String,
    entries: usize,
    stack_len: usize,
    snippets: usize,
    clipboard_backend: String,
    index_status: String,
}

/// État du runtime (version, dossier de données, compteurs).
#[tauri::command]
fn diagnostics() -> Diagnostics {
    let entries = store::load_entries().unwrap_or_default();
    Diagnostics {
        version: env!("CARGO_PKG_VERSION").to_string(),
        data_dir: util::data_dir().to_string_lossy().into_owned(),
        entries: entries.len(),
        stack_len: paste_stack::stack_len().unwrap_or(0),
        snippets: snippets::list_snippets().unwrap_or_default().len(),
        clipboard_backend: clipboard::install_hint().to_string(),
        index_status: fs_index::status(),
    }
}

/// Renvoie l'image enregistrée d'une entrée (base64 + mime) pour l'affichage frontend.
#[derive(Serialize)]
struct ImageDto {
    base64: String,
    mime_type: String,
    size: usize,
}

#[tauri::command]
fn get_image(id: String) -> Result<ImageDto, String> {
    let (bytes, mime) = store::get_image(&id).map_err(to_err)?;
    Ok(ImageDto {
        size: bytes.len(),
        base64: base64_encode(&bytes),
        mime_type: mime,
    })
}

/// Liste les snippets.
#[tauri::command]
fn list_snippets() -> Result<Vec<String>, String> {
    snippets::list_snippets().map_err(to_err)
}

/// Crée ou met à jour un snippet.
#[tauri::command]
fn add_snippet(name: String, content: String) -> Result<(), String> {
    snippets::add_snippet(&name, &content).map_err(to_err)
}

/// Recopie un snippet dans le presse-papiers système.
#[tauri::command]
fn copy_snippet(name: String) -> Result<(), String> {
    let content = snippets::get_snippet(&name)
        .map_err(to_err)?
        .ok_or_else(|| format!("snippet « {} » introuvable", name))?;
    clipboard::write_clipboard(&content).map_err(to_err)
}

/// Supprime un snippet.
#[tauri::command]
fn delete_snippet(name: String) -> Result<bool, String> {
    snippets::delete_snippet(&name).map_err(to_err)
}

/// Enregistre un nouveau clip (ex : glisser-déposer depuis la fenêtre).
/// Auto-catégorisé via le classifyur partagé.
#[tauri::command]
fn save_clip(text: String) -> Result<String, String> {
    let trimmed = text.trim().to_string();
    if trimmed.is_empty() {
        return Err("le contenu est vide".to_string());
    }
    let kind = classify::classify(&trimmed).as_str().to_string();
    let id = store::add_entry(&kind, &trimmed).map_err(to_err)?;
    Ok(id)
}

fn main() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .invoke_handler(tauri::generate_handler![
            list_entries,
            search_entries,
            get_content,
            copy_entry,
            copy_and_paste,
            snippet_and_paste,
            get_image,
            toggle_pin,
            delete_entry,
            push_to_stack,
            stack_next,
            stack_paste_next,
            list_stack,
            clear_stack,
            stats,
            list_snippets,
            add_snippet,
            copy_snippet,
            delete_snippet,
            save_clip,
            diagnostics,
            set_capture,
            capture_status
        ])
        .setup(|app| {
            start_watcher(app.handle().clone());
            setup_tray(app)?;
            setup_global_shortcut(app)?;
            Ok(())
        })
        .run(tauri::generate_context!());

    if let Err(e) = result {
        // Erreur visible : log fichier + stderr + code 1.
        let log_path = util::data_dir().join("gui-error.log");
        let msg = format!("ClipBoardRS GUI — démarrage impossible : {}", e);
        let _ = std::fs::create_dir_all(util::data_dir());
        let _ = std::fs::write(&log_path, format!("{}\n\n(see data_dir: {})", msg, util::data_dir().to_string_lossy()));
        eprintln!("{}", msg);
        eprintln!("\nLe log détaillé : {}", log_path.to_string_lossy());
        std::process::exit(1);
    }
}
