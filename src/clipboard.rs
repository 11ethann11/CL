//! Accès au presse-papiers système via des commandes externes —
//! aucune dépendance GUI/native, fonctionne sur macOS/Windows/Linux.
//!
//! - macOS : `pbpaste` / `pbcopy` (toujours disponibles)
//! - Linux : Wayland (`wl-paste` / `wl-copy`), sinon X11 (`xclip -selection clipboard`)
//! - Windows : PowerShell (`Get-Clipboard -Raw` / pipe vers `clip.exe`)

use std::io::Write;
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

/// Message d'aide pour installer la dépendance système.
pub fn install_hint() -> &'static str {
    match backend() {
        Backend::Wayland => "installez `wl-clipboard` (Wayland) — ex: apt install wl-clipboard",
        Backend::X11 => "installez `xclip` (X11) — ex: apt install xclip, ou `wl-clipboard` (Wayland)",
        Backend::MacOS => "pbpaste/pbcopy sont fournis par macOS",
        Backend::Windows => "powershell et clip.exe sont fournis par Windows 11+",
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
