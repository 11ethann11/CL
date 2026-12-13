//! Stockage local, sans dépendance :
//! - `~/.clipstack/history.log` : une ligne par entrée (`id \u{1f} ts \u{1f} kind \u{1f} pinned \u{1f} preview`)
//! - `~/.clipstack/contents/<id>.txt` : le contenu complet brut
//! - `~/.clipstack/stack.queue` : la file des clips à coller
//! - `~/.clipstack/snippets/<nom>.txt` : les snippets
//!
//! Ce format est volontairement simple et lisible (aucune JSON parsing),
//! mais robuste aux octets arbitraires.

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;

use crate::util;

// ----------------------------------------------------------------------
// Cryptage des entrées "secret" au repos (AES-256-GCM)
// ----------------------------------------------------------------------
// Fichier : CE1\n + nonce[12] + ciphertext(tag inclus)
// La clé (32 octets aléatoires) vit dans ~/.clipstack/.key (0600, Unix).

const SECRET_MAGIC: &[u8] = b"CE1\n";

fn secret_key_path() -> PathBuf {
    util::data_dir().join(".key")
}

/// Charge la clé existante ou en génère une (32 octets, 0600 sur Unix).
fn load_or_create_secret_key() -> io::Result<Vec<u8>> {
    let path = secret_key_path();
    if path.exists() {
        let key = fs::read(&path)?;
        if key.len() == 32 {
            return Ok(key);
        }
        // Clé corrompue (trop mince) : on régénère.
        let _ = fs::remove_file(&path);
    }
    let mut key = vec![0u8; 32];
    use rand::RngCore;
    rand::thread_rng().fill_bytes(&mut key);
    util::ensure_dirs()?;
    fs::write(&path, &key)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    Ok(key)
}

/// Chiffre un contenu secrets : AES-256-GCM. Renvoie le payload binaire
/// (CE1\n + nonce + ciphertext).
fn encrypt_secret_payload(content: &str) -> io::Result<Vec<u8>> {
    use aes_gcm::aead::{Aead, KeyInit};
    use aes_gcm::{Aes256Gcm, Nonce};

    let key = load_or_create_secret_key()?;
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;

    let mut nonce_bytes = [0u8; 12];
    use rand::RngCore;
    rand::thread_rng().fill_bytes(&mut nonce_bytes);

    let nonce = Nonce::from_slice(&nonce_bytes);
    let mut out = SECRET_MAGIC.to_vec();
    out.extend_from_slice(&nonce_bytes);
    let ct = cipher
        .encrypt(nonce, content.as_bytes())
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    out.extend_from_slice(&ct);
    Ok(out)
}

/// Charge la clé existante sans en créer une (échec si absente/corrompue).
fn load_existing_secret_key() -> io::Result<Option<Vec<u8>>> {
    let path = secret_key_path();
    if !path.exists() {
        return Ok(None);
    }
    let key = fs::read(&path)?;
    if key.len() != 32 {
        return Ok(None);
    }
    Ok(Some(key))
}

/// Déchiffre un payload. Renvoie `None` si le format ne correspond pas
/// (fichier en clair) ou si le déchiffrement échoue.
fn decrypt_secret_payload(bytes: &[u8]) -> Option<String> {
    if !bytes.starts_with(SECRET_MAGIC) {
        return None;
    }
    if bytes.len() < SECRET_MAGIC.len() + 12 + 16 {
        return None;
    }
    use aes_gcm::aead::{Aead, KeyInit};
    use aes_gcm::{Aes256Gcm, Nonce};

    let mut key = load_existing_secret_key().ok()??;
    let cipher = Aes256Gcm::new_from_slice(&key).ok()?;
    let nonce_offset = SECRET_MAGIC.len();
    let nonce = Nonce::from_slice(&bytes[nonce_offset..nonce_offset + 12]);
    let ct = &bytes[nonce_offset + 12..];
    let pt = cipher.decrypt(nonce, ct).ok()?;
    key.fill(0);
    String::from_utf8(pt).ok()
}

pub const SEP: char = '\u{1F}';

#[derive(Debug, Clone)]
pub struct Entry {
    pub id: String,
    pub ts: i64,
    pub kind: String,
    pub pinned: bool,
    pub preview: String,
}

impl Entry {
    pub fn new(kind: &str, preview: &str, id: String, ts: i64) -> Entry {
        Entry {
            id,
            ts,
            kind: kind.to_string(),
            pinned: false,
            preview: preview.to_string(),
        }
    }

    fn to_line(&self) -> String {
        let preview = sanitize_field(&self.preview);
        format!(
            "{}{}{}{}{}{}{}{}{}",
            self.id,
            SEP,
            self.ts,
            SEP,
            self.kind,
            SEP,
            if self.pinned { "1" } else { "0" },
            SEP,
            preview
        )
    }

    fn from_line(line: &str) -> Option<Entry> {
        let mut parts = line.splitn(5, SEP);
        let id = parts.next()?.trim().to_string();
        let ts: i64 = parts.next()?.trim().parse().ok()?;
        let kind = parts.next()?.trim().to_string();
        let pinned = parts.next()?.trim() == "1";
        let preview = parts.next().unwrap_or("").to_string();
        if id.is_empty() || kind.is_empty() {
            return None;
        }
        Some(Entry { id, ts, kind, pinned, preview })
    }
}

/// Nettoie une chaîne destinée à une ligne : aucun saut de ligne / séparateur.
fn sanitize_field(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\n' | '\r' | '\t' => ' ',
            c if c == SEP => ' ',
            c => c,
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<&str>>()
        .join(" ")
}

/// Écrit une image dans le stockage (PNG) : `contents/<id>.png`.
/// Renvoie l'id de l'entrée créée.
pub fn add_image_entry(bytes: &[u8]) -> io::Result<String> {
    util::ensure_dirs()?;
    let id = next_id()?;
    let ts = util::now_unix();
    let preview = format!("Image ({})", fmt_size(bytes.len()));
    let mut entry = Entry::new("image", &preview, id, ts);
    let mut candidate = entry.id.clone();
    let mut suffix = 0u32;
    while util::image_path(&candidate, "png").exists() {
        suffix += 1;
        candidate = format!("{}{:02x}", entry.id, suffix);
    }
    entry.id = candidate;
    std::fs::write(util::image_path(&entry.id, "png"), bytes)?;

    // Ligne dans history.log — même mécanisme que add_entry.
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(util::history_path())?;
    if let Err(e) = writeln!(f, "{}", entry.to_line()) {
        let _ = fs::remove_file(util::image_path(&entry.id, "png"));
        return Err(e);
    }
    f.sync_all()?;

    Ok(entry.id)
}

/// Taille lisible d'un fichier en octets.
fn fmt_size(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{} o", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1} Ko", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} Mo", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Lit l'image enregistrée (PNG) et renvoie (données, mime).
pub fn get_image(id: &str) -> io::Result<(Vec<u8>, String)> {
    let path = util::image_path(id, "png");
    let bytes = std::fs::read(&path)
        .map_err(|e| io::Error::new(io::ErrorKind::NotFound, format!("image « {} » introuvable : {}", id, e)))?;
    Ok((bytes, "image/png".to_string()))
}

/// Crée une entrée « fichier » : stocke la liste des chemins absolus
/// (un par ligne) dans `contents/<id>.txt`. Preview = premier fichier
/// (ou « N fichiers »). Renvoie l'id de l'entrée créée.
pub fn add_file_entry(paths: &[std::path::PathBuf]) -> io::Result<String> {
    if paths.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "liste de fichiers vide"));
    }
    util::ensure_dirs()?;
    let id = next_id()?;
    let ts = util::now_unix();
    let preview = if paths.len() == 1 {
        paths[0]
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| paths[0].to_string_lossy().into_owned())
    } else {
        format!("{} fichiers", paths.len())
    };
    let content = paths
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("\n");
    let mut entry = Entry::new("file", &preview, id, ts);
    let mut candidate = entry.id.clone();
    let mut suffix = 0u32;
    while util::content_path(&candidate).exists() {
        suffix += 1;
        candidate = format!("{}{:02x}", entry.id, suffix);
    }
    entry.id = candidate;
    std::fs::write(util::content_path(&entry.id), content)?;

    // Ligne dans history.log
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(util::history_path())?;
    if let Err(e) = writeln!(f, "{}", entry.to_line()) {
        let _ = fs::remove_file(util::content_path(&entry.id));
        return Err(e);
    }
    f.sync_all()?;

    Ok(entry.id)
}

/// Lit la liste des chemins d'une entrée « fichier ».
pub fn get_files(id: &str) -> io::Result<Vec<std::path::PathBuf>> {
    let content = std::fs::read_to_string(util::content_path(id))
        .map_err(|e| io::Error::new(io::ErrorKind::NotFound, format!("fichiers « {} » introuvables : {}", id, e)))?;
    Ok(content
        .lines()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| std::path::PathBuf::from(s))
        .collect())
}

/// Crée une entrée « HTML » : stocke l'HTML brut dans `contents/<id>.txt`.
/// Le preview est le texte brut (sans balises), tronqué à 100 caractères,
/// ou « HTML (N caractères) » si le texte est vide.
///
/// Si le texte dépouillé ressemble à un secret (préfixe connu, champ
/// `password=…`), l'entrée est classée « secret » (contenu chiffré, preview
/// masqué par le GUI) plutôt qu'« html » — pareil que pour un clip texte.
pub fn add_html_entry(html: &str) -> io::Result<String> {
    let trimmed = html.trim();
    if trimmed.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "HTML vide"));
    }
    util::ensure_dirs()?;
    let id = next_id()?;
    let ts = util::now_unix();

    let stripped = util::strip_html_tags(trimmed);
    let is_secret = crate::classify::classify(&stripped) == crate::classify::Kind::Secret;

    let mut preview: String = stripped.chars().take(100).collect();
    if preview.chars().count() < stripped.chars().count() {
        preview.push('…');
    }
    if preview.is_empty() {
        preview = format!("HTML ({} caractères)", trimmed.chars().count());
    }

    let kind = if is_secret { "secret" } else { "html" };

    let mut entry = Entry::new(kind, &preview, id, ts);
    let mut candidate = entry.id.clone();
    let mut suffix = 0u32;
    while util::content_path(&candidate).exists() {
        suffix += 1;
        candidate = format!("{}{:02x}", entry.id, suffix);
    }
    entry.id = candidate;

    let payload = if is_secret {
        encrypt_secret_payload(trimmed)?
    } else {
        trimmed.as_bytes().to_vec()
    };
    fs::write(util::content_path(&entry.id), payload)?;

    // Ligne dans history.log
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(util::history_path())?;
    if let Err(e) = writeln!(f, "{}", entry.to_line()) {
        let _ = fs::remove_file(util::content_path(&entry.id));
        return Err(e);
    }
    f.sync_all()?;

    Ok(entry.id)
}

/// Lit et incrémente le compteur d'ids (unicité séquentielle).
fn next_id() -> io::Result<String> {
    let seq_path = util::data_dir().join("seq");
    let mut seq: u64 = fs::read_to_string(&seq_path)
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0);
    seq += 1;
    fs::write(&seq_path, seq.to_string())?;
    Ok(format!("e{:08}", seq))
}

/// Ajoute une entrée. Renvoie l'id de la nouvelle entrée.
pub fn add_entry(kind: &str, content: &str) -> io::Result<String> {
    util::ensure_dirs()?;

    let preview = util::one_line_preview(content, 160);
    let id = next_id()?;
    let ts = util::now_unix();
    let mut entry = Entry::new(kind, &preview, id, ts);

    // Garantit une empreinte de fichier unique (filet de sécurité).
    let mut candidate = entry.id.clone();
    let mut suffix = 0u32;
    while util::content_path(&candidate).exists() {
        suffix += 1;
        candidate = format!("{}{:02x}", entry.id, suffix);
    }
    entry.id = candidate;

    // Contenu : secrets chiffrés au repos, autres entrées en clair.
    let payload = if kind == "secret" {
        encrypt_secret_payload(content)?
    } else {
        content.as_bytes().to_vec()
    };
    fs::write(util::content_path(&entry.id), payload)?;

    // Ligne dans history.log (nettoyage du fichier de contenu en échec)
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(util::history_path())?;
    if let Err(e) = writeln!(f, "{}", entry.to_line()) {
        let _ = fs::remove_file(util::content_path(&entry.id));
        return Err(e);
    }
    f.sync_all()?;

    Ok(entry.id)
}

/// Charge toutes les entrées, du plus récent au plus ancien.
pub fn load_entries() -> io::Result<Vec<Entry>> {
    let path = util::history_path();
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&path)?;
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        if let Some(e) = Entry::from_line(line) {
            out.push(e);
        }
    }
    out.sort_by(|a, b| b.ts.cmp(&a.ts));
    Ok(out)
}

/// Réécrit complètement history.log (avec un fichier temporaire + rename).
pub fn rewrite_entries(entries: &[Entry]) -> io::Result<()> {
    let tmp = util::data_dir().join("history.log.tmp");
    {
        let mut f = BufWriter::new(fs::File::create(&tmp)?);
        for e in entries {
            writeln!(f, "{}", e.to_line())?;
        }
        f.flush()?;
    }
    fs::rename(&tmp, util::history_path())?;
    Ok(())
}

/// Cherche une entrée par préfixe d'id. Renvoie None si introuvable.
pub fn find_index(entries: &[Entry], id_prefix: &str) -> Result<usize, String> {
    let mut matching: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.id.starts_with(id_prefix))
        .map(|(i, _)| i)
        .collect();
    if matching.is_empty() {
        return Err(format!("entrée introuvable : « {} »", id_prefix));
    }
    if matching.len() == 1 {
        return Ok(matching.remove(0));
    }
    Err(format!(
        "ambigu : {} entrées correspondent à « {} », précise davantage",
        matching.len(),
        id_prefix
    ))
}

/// Lit le contenu complet d'une entrée. Les secrets sont déchiffrés.
/// Si un secret est illisible (clé absente, échec de déchiffrement),
/// l'erreur est renvoyée (jamais le payload chiffré exposé en clair).
pub fn get_content(id: &str) -> io::Result<String> {
    let bytes = fs::read(util::content_path(id))?;
    if bytes.starts_with(SECRET_MAGIC) {
        return decrypt_secret_payload(&bytes).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "secret illisible (clé absente ou invalide)",
            )
        });
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Force l'état "épinglé" d'une entrée (et persiste).
pub fn set_pin(id_prefix: &str, pinned: bool) -> io::Result<Entry> {
    let mut entries = load_entries()?;
    let idx = find_index(&entries, id_prefix)
        .map_err(|e| io::Error::new(io::ErrorKind::NotFound, e))?;
    entries[idx].pinned = pinned;
    rewrite_entries(&entries)?;
    Ok(entries[idx].clone())
}

/// Supprime une entrée (et son fichier de contenu).
/// Supprime les fichiers de contenu (texte et/ou image) liés à une entrée.
fn remove_entry_files(id: &str) {
    let _ = fs::remove_file(util::content_path(id));
    let _ = fs::remove_file(util::image_path(id, "png"));
    let _ = fs::remove_file(util::image_path(id, "jpg"));
    let _ = fs::remove_file(util::image_path(id, "jpeg"));
    let _ = fs::remove_file(util::image_path(id, "webp"));
    let _ = fs::remove_file(util::image_path(id, "gif"));
}

pub fn delete_entry(id_prefix: &str) -> io::Result<Entry> {
    let mut entries = load_entries()?;
    let idx = find_index(&entries, id_prefix)
        .map_err(|e| io::Error::new(io::ErrorKind::NotFound, e))?;
    let removed = entries.remove(idx);
    rewrite_entries(&entries)?;
    remove_entry_files(&removed.id);
    Ok(removed)
}

/// Plan de nettoyage : renvoie les entrées qui seraient supprimées.
/// - Les entrées épinglées ne sont jamais retirées pour l'age.
/// - L'age max n'est appliqué qu'aux entrées non épinglées.
/// - Le plafond de nombre retient les plus récentes, épinglées inclues.
pub fn plan_cleanup(max_age_days: Option<i64>, max_count: usize, now: i64) -> Vec<Entry> {
    let entries = load_entries().unwrap_or_default();
    let mut removed = Vec::new();
    let mut unpinned_kept = 0usize;
    for e in entries {
        if e.pinned {
            // Épinglées : conservées quoi qu'il arrive (comme ORTU).
            continue;
        }
        let age = (now - e.ts).max(0) / 86400;
        if let Some(limit) = max_age_days {
            if age > limit {
                removed.push(e);
                continue;
            }
        }
        if max_count > 0 && unpinned_kept >= max_count {
            removed.push(e);
            continue;
        }
        unpinned_kept += 1;
    }
    removed
}

/// Retire les entrées correspondant au plan de nettoyage.
/// Mode dry-run : ne fait rien au disque, renvoie (removed, true).
pub fn apply_cleanup(max_age_days: Option<i64>, max_count: usize, dry_run: bool) -> io::Result<(Vec<Entry>, bool)> {
    let removed = plan_cleanup(max_age_days, max_count, util::now_unix());
    if dry_run {
        return Ok((removed, true));
    }
    if removed.is_empty() {
        return Ok((removed, false));
    }
    let ids: HashSet<String> = removed.iter().map(|e| e.id.clone()).collect();
    let mut entries = load_entries()?;
    entries.retain(|e| !ids.contains(&e.id));
    rewrite_entries(&entries)?;
    for e in &removed {
        remove_entry_files(&e.id);
    }
    Ok((removed, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_round_trip_preserves_fields() {
        let e = Entry {
            id: "abc123".to_string(),
            ts: 1795000000,
            kind: "url".to_string(),
            pinned: true,
            preview: "hello world".to_string(),
        };
        let line = e.to_line();
        let back = Entry::from_line(&line).expect("parse");
        assert_eq!(back.id, "abc123");
        assert_eq!(back.ts, 1795000000);
        assert_eq!(back.kind, "url");
        assert!(back.pinned);
        assert_eq!(back.preview, "hello world");
    }

    #[test]
    fn sanitize_line_strips_sep_and_newlines() {
        let dirty = "a\n\r b\t c\u{1F}d";
        let s = sanitize_field(dirty);
        assert_eq!(s, "a b c d");
    }

    #[test]
    fn fmt_size_formats_bytes() {
        assert_eq!(fmt_size(0), "0 o");
        assert_eq!(fmt_size(512), "512 o");
        assert_eq!(fmt_size(1536), "1.5 Ko");
        assert_eq!(fmt_size(7 * 1024 * 1024), "7.0 Mo");
    }

    #[test]
    fn image_preview_looks_like_a_preview() {
        // La preview d'une image doit être un texte simple (sans contrôle) qui
        // indique sa taille — vérifié ici via la formule (pure).
        let preview = format!("Image ({})", fmt_size(2048));
        assert_eq!(preview, "Image (2.0 Ko)");
        assert!(!preview.contains('\u{1F}'));
    }
}
