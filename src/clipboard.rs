//! Accès au presse-papiers système.
//!
//! - Images / fichiers (capture et lecture) : `arboard` — API native OS
//!   (CF_DIB/CF_BITMAP sur Windows, PNG sous `image/png` sur macOS/Wayland,
//!   FileList sur Windows/macOS/Linux). Pas de sous-processus.
//! - Texte : commandes externes (départements historiques) —
//!   macOS : `pbpaste` / `pbcopy` · Linux : `wl-paste`/`wl-copy` (Wayland)
//!   ou `xclip` (X11) · Windows : `Get-Clipboard` / `clip.exe`
//!   (la couche texte n'a pas encore été migrée vers `arboard`).

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
// Les variantes existent pour tous les OS supportés (Wayland/X11/macOS/Windows/autres) —
// construites uniquement selon `backend()` et `#[cfg]`, d'où les variants "non construits"
// selon la plateforme de build. Volontairement allow(dead_code).
#[allow(dead_code)]
pub enum Backend {
    Wayland,
    X11,
    MacOS,
    Windows,
    Unsupported,
}

pub fn backend() -> Backend {
    #[cfg(target_os = "linux")]
    {
        if std::env::var("WAYLAND_DISPLAY").is_ok() {
            return Backend::Wayland;
        }
        return Backend::X11;
    }
    #[cfg(target_os = "macos")]
    {
        return Backend::MacOS;
    }
    #[cfg(target_os = "windows")]
    {
        return Backend::Windows;
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        return Backend::Unsupported;
    }
}

/// Sur Windows, empêche le lancement d'un enfant de créer sa propre fenêtre
/// console. Sans ce drapeau, un processus GUI (windows_subsystem = "windows")
/// voit apparaître une console nouvelle à chaque appel — c'est ce qui rendait
/// la cmd qui "s'ouvre et se ferme en boucle" au démarrage.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[cfg(windows)]
fn no_console_child(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn no_console_child(_cmd: &mut Command) {}

fn output(cmd: &str, args: &[&str]) -> Result<String, String> {
    let mut command = Command::new(cmd);
    command.args(args);
    no_console_child(&mut command);
    let out: Output = command
        .output()
        .map_err(|e| format!("commande « {} » impossible : {}", cmd, e))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("« {} » a échoué : {}", cmd, err.trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn write_stdin(cmd: &str, args: &[&str], input: &str) -> Result<(), String> {
    let mut command = Command::new(cmd);
    command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    no_console_child(&mut command);
    let mut child = command
        .spawn()
        .map_err(|e| format!("commande « {} » impossible : {}", cmd, e))?;

    // Écrire dans un thread séparé pour éviter le deadlock sur gros contenu.
    let mut stdin = child.stdin.take().ok_or_else(|| "stdin introuvable".to_string())?;
    let input_owned = input.to_string();
    let handle = std::thread::spawn(move || stdin.write_all(input_owned.as_bytes()));
    let out = child.wait_with_output().map_err(|e| {
        format!("attente « {} » impossible : {}", cmd, e)
    })?;
    let _ = handle.join();
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("« {} » a échoué : {}", cmd, err.trim()));
    }
    Ok(())
}

/// Lit le contenu actuel du presse-papiers (texte).
pub fn read_clipboard() -> Result<Option<String>, String> {
    let content = match backend() {
        Backend::Wayland => output("wl-paste", &["--no-newline"])?,
        Backend::X11 => output("xclip", &["-selection", "clipboard", "-o"])?,
        Backend::MacOS => output("pbpaste", &[])?,
        Backend::Windows => output(
            "powershell",
            &["-NoProfile", "-Command", "Get-Clipboard -Raw"],
        )?,
        Backend::Unsupported => {
            return Err(
                "plateforme non supportée pour l'accès au presse-papiers".to_string(),
            )
        }
    };
    if content.is_empty() {
        Ok(None)
    } else {
        Ok(Some(content))
    }
}

/// Écrit un texte dans le presse-papiers système.
pub fn write_clipboard(text: &str) -> Result<(), String> {
    match backend() {
        Backend::Wayland => write_stdin("wl-copy", &[], text),
        Backend::X11 => write_stdin("xclip", &["-selection", "clipboard", "-i"], text),
        Backend::MacOS => write_stdin("pbcopy", &[], text),
        Backend::Windows => write_stdin("clip", &[], text),
        Backend::Unsupported => Err(
            "plateforme non supportée pour l'accès au presse-papiers".to_string(),
        ),
    }
}

/// Lit l'image actuelle du presse-papiers (PNG).
/// Renvoie `None` si le presse-papiers ne contient pas d'image.
/// Utilise `arboard` (API native OS) + `image` crate pour encoder le PNG.
pub fn read_image() -> Result<Option<Vec<u8>>, String> {
    let mut clipboard = arboard::Clipboard::new()
        .map_err(|e| format!("presse-papiers indisponible : {}", e))?;
    let img = match clipboard.get_image() {
        Ok(img) => img,
        Err(arboard::Error::ContentNotAvailable) => return Ok(None),
        Err(e) => return Err(format!("lecture image impossible : {}", e)),
    };
    let (w, h) = (img.width as u32, img.height as u32);
    if w == 0 || h == 0 {
        return Ok(None);
    }
    let raw = img.into_owned_bytes();
    let expected = (w as usize) * (h as usize) * 4;
    if raw.len() != expected {
        return Err(format!(
            "taille image incohérente ({} octets pour {}x{} RGBA)",
            raw.len(), w, h
        ));
    }
    let rgba = image::RgbaImage::from_raw(w, h, raw.to_vec())
        .ok_or_else(|| "pixel buffer invalide".to_string())?;
    let mut png = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut png);
    rgba.write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(|e| format!("encodage PNG impossible : {}", e))?;
    Ok(Some(png))
}

/// Écrit une image (PNG) dans le presse-papiers système.
pub fn write_image(bytes: &[u8]) -> Result<(), String> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| format!("image PNG invalide : {}", e))?;
    let rgba = img.to_rgba8();
    let data = arboard::ImageData {
        width: rgba.width() as usize,
        height: rgba.height() as usize,
        bytes: std::borrow::Cow::Owned(rgba.into_raw()),
    };
    let mut clipboard = arboard::Clipboard::new()
        .map_err(|e| format!("presse-papiers indisponible : {}", e))?;
    clipboard
        .set_image(data)
        .map_err(|e| format!("écriture image impossible : {}", e))?;
    Ok(())
}

/// Lit la liste des fichiers copiés au presse-papiers (arboard).
/// Renvoie une liste vide si le presse-papiers ne contient pas de fichiers
/// (ou en priorité du texte/de l'image — voir le watcher).
pub fn read_files() -> Result<Vec<PathBuf>, String> {
    let mut clipboard = arboard::Clipboard::new()
        .map_err(|e| format!("presse-papiers indisponible : {}", e))?;
    match clipboard.get().file_list() {
        Ok(paths) => Ok(paths),
        Err(arboard::Error::ContentNotAvailable) => Ok(Vec::new()),
        Err(e) => Err(format!("lecture fichiers impossible : {}", e)),
    }
}

/// Écrit la liste des fichiers dans le presse-papiers système.
/// (Les fichiers ne sont pas modifiés — seul leur chemin est copié.)
pub fn write_files(paths: &[PathBuf]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut clipboard = arboard::Clipboard::new()
        .map_err(|e| format!("presse-papiers indisponible : {}", e))?;
    clipboard
        .set()
        .file_list(paths)
        .map_err(|e| format!("écriture fichiers impossible : {}", e))
}

/// Lit le contenu HTML (text/html) du presse-papiers.
/// Renvoie `None` si le presse-papiers ne contient pas de format HTML.
pub fn read_html() -> Result<Option<String>, String> {
    let mut clipboard = arboard::Clipboard::new()
        .map_err(|e| format!("presse-papiers indisponible : {}", e))?;
    match clipboard.get().html() {
        Ok(html) => {
            let t = html.trim().to_string();
            if t.is_empty() {
                Ok(None)
            } else {
                Ok(Some(t))
            }
        }
        Err(arboard::Error::ContentNotAvailable) => Ok(None),
        Err(e) => Err(format!("lecture HTML impossible : {}", e)),
    }
}

/// Écrit un HTML (+ texte alternatif en plain text) dans le presse-papiers.
pub fn write_html(html: &str, alt_text: Option<&str>) -> Result<(), String> {
    let mut clipboard = arboard::Clipboard::new()
        .map_err(|e| format!("presse-papiers indisponible : {}", e))?;
    clipboard
        .set()
        .html(html.to_string(), alt_text.map(|a| a.to_string()))
        .map_err(|e| format!("écriture HTML impossible : {}", e))
}

/// Message d'aide pour installer la dépendance système.
pub fn install_hint() -> &'static str {
    match backend() {
        Backend::Wayland => "Wayland natif via `arboard` (images/fichiers) — texte via `wl-paste`/`wl-copy`",
        Backend::X11 => "X11 natif via `arboard` (images/fichiers) — texte via `xclip`",
        Backend::MacOS => "macOS natif via `arboard` (images/fichiers) — texte via pbpaste/pbcopy",
        Backend::Windows => "Windows natif via `arboard` (images/fichiers) — texte via clip.exe",
        Backend::Unsupported => "aucune dépendance connue pour cette plateforme",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_is_not_supported_on_unknown_platforms() {
        // Vérifie seulement que l'appel ne panique pas.
        let _ = backend();
    }
}
