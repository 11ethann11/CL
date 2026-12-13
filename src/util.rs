//! Utilitaires partagés : chemins, formats de date, masquage.
//! Tout est std-only pour rester portable et sans dépendance.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Nom du dossier de stockage, créé dans le répertoire personnel.
pub const DIR_NAME: &str = ".clipstack";

/// Renvoie le répertoire personnel de l'utilisateur. Sans `dirs` crate.
pub fn home_dir() -> PathBuf {
    for key in ["HOME", "USERPROFILE", "APPDATA"] {
        if let Ok(p) = std::env::var(key) {
            if !p.is_empty() {
                return PathBuf::from(p);
            }
        }
    }
    PathBuf::from(".")
}

pub fn data_dir() -> PathBuf {
    home_dir().join(DIR_NAME)
}

pub fn history_path() -> PathBuf {
    data_dir().join("history.log")
}

pub fn contents_dir() -> PathBuf {
    data_dir().join("contents")
}

pub fn content_path(id: &str) -> PathBuf {
    contents_dir().join(format!("{}.txt", id))
}

pub fn image_path(id: &str, ext: &str) -> PathBuf {
    contents_dir().join(format!("{}.{}", id, ext))
}

pub fn stack_path() -> PathBuf {
    data_dir().join("stack.queue")
}

pub fn snippets_dir() -> PathBuf {
    data_dir().join("snippets")
}

pub fn ensure_dirs() -> std::io::Result<()> {
    std::fs::create_dir_all(data_dir())?;
    std::fs::create_dir_all(contents_dir())?;
    std::fs::create_dir_all(snippets_dir())?;
    Ok(())
}

/// Timestamp Unix (secondes) à l'instant où la commande tourne.
pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Supprime les balises HTML (et leur script/style) pour produire un
/// preview texte brut. Le texte conservé conserve sa casse.
pub fn strip_html_tags(html: &str) -> String {
    let chars: Vec<char> = html.chars().collect();
    let n = chars.len();
    let mut out = String::new();
    let mut i = 0usize;

    // Préfixe ASCII insensible à la casse, comparé sur les `char` de `html`.
    fn starts_with_ci(slice: &[char], pos: usize, prefix: &str) -> bool {
        let mut pos = pos;
        for p in prefix.chars() {
            match slice.get(pos) {
                Some(&c) if c.to_ascii_lowercase() == p.to_ascii_lowercase() => pos += 1,
                _ => return false,
            }
        }
        true
    }

    while i < n {
        // <script> / <style> : sauter le bloc entier (y compris le contenu)
        if starts_with_ci(&chars, i, "<script") {
            i += 7; // on casse le préfixe, on repart après "<script"
            let mut depth = 1i32;
            while i < n && depth > 0 {
                if starts_with_ci(&chars, i, "<script") {
                    depth += 1;
                    i += 7;
                } else if starts_with_ci(&chars, i, "</script>") {
                    depth -= 1;
                    i += 9;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        if starts_with_ci(&chars, i, "<style") {
            i += 6;
            let mut depth = 1i32;
            while i < n && depth > 0 {
                if starts_with_ci(&chars, i, "<style") {
                    depth += 1;
                    i += 6;
                } else if starts_with_ci(&chars, i, "</style>") {
                    depth -= 1;
                    i += 8;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        let c = chars[i];
        if c == '<' {
            // saute la balise jusqu'au '>' puis recommence
            match chars[i..].iter().position(|&x| x == '>') {
                Some(rel) => i += rel + 1,
                None => i = n,
            }
            continue;
        }
        out.push(c);
        i += 1;
    }

    // Normaliser les espaces multiples
    let mut result = String::new();
    let mut prev_space = false;
    for c in out.chars() {
        if c == ' ' || c == '\t' || c == '\n' || c == '\r' {
            if !prev_space && !result.is_empty() {
                result.push(' ');
            }
            prev_space = true;
        } else {
            result.push(c);
            prev_space = false;
        }
    }
    result.trim().to_string()
}

/// Preview d'une ligne, sans sauts de ligne ni séparateurs internes.
pub fn one_line_preview(s: &str, max_chars: usize) -> String {
    let mut flat = String::new();
    let mut prev_space = false;
    for ch in s.chars() {
        let c = if ch == '\n' || ch == '\r' || ch == '\t' { ' ' } else { ch };
        if c == ' ' {
            if !prev_space && !flat.is_empty() {
                flat.push(' ');
            }
            prev_space = true;
        } else {
            flat.push(c);
            prev_space = false;
        }
    }
    let flat = flat.trim().to_string();
    if flat.chars().count() > max_chars {
        let truncated: String = flat.chars().take(max_chars - 1).collect();
        return format!("{}…", truncated.trim());
    }
    flat
}

/// Conversion (jours depuis le 01/01/1970) -> (année, mois, jour).
/// Algorithme Hinnant, identique à `chrono` pour les dates sensibles.
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 }.div_euclid(146097);
    let doe = z - era * 146097; // jours dans l'ère [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; // [0, 399]
    let mut y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    if m <= 2 {
        y += 1;
    }
    (y, m as u32, d as u32)
}

/// Formatage "YYYY-MM-DD HH:MM" en UTC (pas de libc en std pur).
pub fn fmt_datetime(unix_ts: i64) -> String {
    let days = unix_ts.div_euclid(86400);
    let secs = unix_ts.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    let hh = secs / 3600;
    let mm = (secs % 3600) / 60;
    format!("{:04}-{:02}-{:02} {:02}:{:02}", y, m, d, hh, mm)
}

/// Masque un secret : prends les 6 premiers caractères et les 4 derniers.
/// Jamais plus que le résumé au début, jamais le secret en clair.
pub fn mask_secret(s: &str) -> String {
    let t = s.trim();
    let n = t.chars().count();
    if n <= 12 {
        return "•".repeat(8);
    }
    let chars: Vec<char> = t.chars().collect();
    let head: String = chars.iter().take(6).collect();
    let tail: String = chars[n - 4..].iter().collect();
    format!("{}…{}", head, tail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_date_2026_12_12() {
        // 2026-12-12 UTC, en jours depuis 1970-01-01
        let days = 20799i64;
        let (y, m, d) = civil_from_days(days);
        assert_eq!((y, m, d), (2026, 12, 12));
    }

    #[test]
    fn civil_date_1969() {
        let (y, m, d) = civil_from_days(-100);
        assert_eq!((y, m, d), (1969, 9, 23));
    }

    #[test]
    fn preview_collapses_whitespace() {
        let s = "line one\n  line\ttwo   three";
        assert_eq!(one_line_preview(s, 160), "line one line two three");
    }

    #[test]
    fn preview_truncates_long() {
        let s = "a".repeat(200);
        let p = one_line_preview(&s, 10);
        assert!(p.chars().count() <= 10);
    }

    #[test]
    fn mask_shows_edges_keeps_length_sanity() {
        let s = "sk-abcdefghijklmnop1234567890";
        let m = mask_secret(s);
        assert!(m.starts_with("sk-abc"));
        assert!(m.ends_with("7890"));
        assert!(!m.contains("defghijklmnop1234567890"));
    }

    #[test]
    fn mask_short_secret_is_all_dots() {
        assert_eq!(mask_secret("short"), "•".repeat(8));
    }

    #[test]
    fn strip_html_removes_tags_and_collapses_space() {
        assert_eq!(strip_html_tags("<b>Hello</b> <i>world</i>"), "Hello world");
        assert_eq!(strip_html_tags("<p>one</p>\n<p>two</p>"), "one two");
    }

    #[test]
    fn strip_html_drops_script_and_style_blocks() {
        let html = "<p>Keep</p><script>alert('x')</script><style>.a{}</style><p>Also</p>";
        assert_eq!(strip_html_tags(html), "Keep Also");
    }

    #[test]
    fn strip_html_tags_are_case_insensitive() {
        assert_eq!(strip_html_tags("<B>Hi</B> <SCRIPT>x</SCRIPT><p>there</p>"), "Hi there");
    }

    #[test]
    fn strip_html_handles_unclosed_tags() {
        assert_eq!(strip_html_tags("<b>Unclosed"), "Unclosed");
    }

    #[test]
    fn datetime_formats_utc() {
        // 2026-12-12 20:30 UTC -> calculé depuis un epoch approximatif
        let ts = 1797107400i64; // 2026-12-12 20:30 UTC
        let s = fmt_datetime(ts);
        assert!(s.starts_with("2026-12-12"));
        assert!(s.ends_with("20:30"));
    }
}
