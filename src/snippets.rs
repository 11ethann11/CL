//! Snippets réutilisables : ajout, liste, copie, suppression.

use std::fs;
use std::io::{self, Read};

use crate::util;

/// Normalise un nom de snippet (minuscule, alphanumérique + - + _).
pub fn sanitize_name(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'à' | 'â' | 'ä' => 'a',
            'ô' => 'o',
            'ç' => 'c',
            'ï' => 'i',
            'î' => 'i',
            'ù' | 'û' | 'ü' => 'u',
            c if c.is_ascii_alphanumeric() || c == '-' || c == '_' => c.to_ascii_lowercase(),
            _ => '-',
        })
        .collect::<String>()
}

pub fn add_snippet(name: &str, content: &str) -> io::Result<()> {
    let safe = sanitize_name(name);
    if safe.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "nom de snippet invalide",
        ));
    }
    util::ensure_dirs()?;
    fs::write(util::snippets_dir().join(format!("{}.txt", safe)), content)?;
    Ok(())
}

pub fn delete_snippet(name: &str) -> io::Result<bool> {
    let safe = sanitize_name(name);
    let path = util::snippets_dir().join(format!("{}.txt", safe));
    if path.exists() {
        fs::remove_file(path)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

pub fn get_snippet(name: &str) -> io::Result<Option<String>> {
    let safe = sanitize_name(name);
    let path = util::snippets_dir().join(format!("{}.txt", safe));
    if !path.exists() {
        return Ok(None);
    }
    let mut s = String::new();
    fs::File::open(&path)?.read_to_string(&mut s)?;
    Ok(Some(s))
}

pub fn list_snippets() -> io::Result<Vec<String>> {
    util::ensure_dirs()?;
    let mut names = Vec::new();
    for entry in fs::read_dir(util::snippets_dir())? {
        let entry = entry?;
        let path = entry.path();
        if let Some(ext) = path.extension() {
            if ext == "txt" {
                if let Some(stem) = path.file_stem() {
                    names.push(stem.to_string_lossy().into_owned());
                }
            }
        }
    }
    names.sort();
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_keeps_basic_names() {
        assert_eq!(sanitize_name("Mon Snippet-1"), "mon-snippet-1");
        assert_eq!(sanitize_name("Café_2"), "cafe_2");
        assert_eq!(sanitize_name("a b c"), "a-b-c");
    }
}
