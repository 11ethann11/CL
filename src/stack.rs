//! Pile de collage (FIFO, façon "paste stack" d'ORTU) :
//! on charge des clips en file et on les colle dans l'ordre.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};

use crate::util;

/// Renvoie tous les ids en file, du plus ancien au plus récent.
pub fn list_queue() -> io::Result<Vec<String>> {
    let path = util::stack_path();
    if !path.exists() {
        return Ok(vec![]);
    }
    let text = fs::read_to_string(&path)?;
    Ok(text
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect())
}

/// Ajoute un clip à la fin de la file.
pub fn push_stack(id: &str) -> io::Result<()> {
    util::ensure_dirs()?;
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(util::stack_path())?;
    writeln!(f, "{}", id)?;
    Ok(())
}

/// Retire et renvoie le premier élément de la file (FIFO).
pub fn pop_stack() -> io::Result<Option<String>> {
    let path = util::stack_path();
    let mut queue = list_queue()?;
    if queue.is_empty() {
        return Ok(None);
    }
    let first = queue.remove(0);
    if queue.is_empty() {
        let _ = fs::remove_file(&path);
    } else {
        fs::write(&path, queue.join("\n") + "\n")?;
    }
    Ok(Some(first))
}

/// Vider la pile de collage.
pub fn clear_stack() -> io::Result<()> {
    let _ = fs::remove_file(util::stack_path());
    Ok(())
}

/// Taille de la file.
pub fn stack_len() -> io::Result<usize> {
    Ok(list_queue()?.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_is_empty_when_missing() {
        // Ne touche pas au disque réel : on teste seulement que la file
        // est vide quand le fichier n'existe pas.
        let tmp = util::stack_path();
        if tmp.exists() {
            // Ne pas supprimer les données du user ; ignorer le test.
            return;
        }
        assert!(list_queue().unwrap().is_empty());
    }
}
