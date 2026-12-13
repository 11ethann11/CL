//! Index de recherche plein-texte (FTS5 via `rusqlite`).
//!
//! Architecture :
//! - `~/.clipstack/history.log` reste la **source de vérité**.
//! - `~/.clipstack/search.db` est une **copie dérivée** (table FTS5), reconstruite
//!   paresseusement quand `history.log` a changé (mtime).
//! - Les requêtes ne lisent QUE la base (index) et non le disque d'historique —
//!   pour les 10k+ entrées, la recherche reste ~100× plus rapide qu'un scan
//!   linéaire en mémoire.
//!
//! En cas d'échec d'ouverture / de build, l'appelant retombe sur la recherche
//! en mémoire (voir `search_entries` côté GUI).

use std::fs;
use std::path::PathBuf;

use rusqlite::{params, Connection};

use crate::store;
use crate::util;

/// Entrée de l'index, sans le contenu complet.
#[derive(Debug, Clone)]
pub struct IndexEntry {
    pub id: String,
    pub ts: i64,
    pub kind: String,
    pub pinned: bool,
    pub preview: String,
}

fn db_path() -> PathBuf {
    util::data_dir().join("search.db")
}

fn open() -> rusqlite::Result<Connection> {
    let _ = util::ensure_dirs();
    Connection::open(db_path())
}

fn ensure_schema(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE VIRTUAL TABLE IF NOT EXISTS items_fts USING fts5(
            id UNINDEXED, ts UNINDEXED, kind UNINDEXED, pinned UNINDEXED, preview,
            tokenize='unicode61 remove_diacritics 2'
        );
        CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT);",
    )
}

fn mtime_of(path: &std::path::Path) -> Option<i64> {
    let meta = fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    let ts = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(ts.as_secs() as i64)
}

fn stored_mtime(conn: &Connection) -> Option<i64> {
    let mut stmt = conn
        .prepare("SELECT value FROM meta WHERE key = 'built_mtime'")
        .ok()?;
    let mut rows = stmt.query(params![]).ok()?;
    if let Some(row) = rows.next().ok()? {
        let v: String = row.get(0).ok()?;
        v.parse().ok()
    } else {
        None
    }
}

fn set_mtime(conn: &Connection, mtime: i64) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO meta(key, value) VALUES('built_mtime', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![mtime.to_string()],
    )?;
    Ok(())
}

/// Reconstruit l'index si history.log a changé. Renvoie le nombre d'entrées.
fn rebuild(conn: &Connection) -> rusqlite::Result<usize> {
    let entries = store::load_entries().unwrap_or_default();
    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM items_fts", params![])?;
    {
        let mut stmt = tx.prepare(
            "INSERT INTO items_fts(id, ts, kind, pinned, preview) VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for e in &entries {
            // Les secrets ne sont PAS indexés (restent chiffrés/masqués).
            if e.kind == "secret" {
                continue;
            }
            stmt.execute(params![
                e.id,
                e.ts,
                e.kind,
                if e.pinned { 1 } else { 0 },
                e.preview,
            ])?;
        }
    }
    set_mtime(&tx, mtime_of(&util::history_path()).unwrap_or(0))?;
    tx.commit()?;
    Ok(entries
        .iter()
        .filter(|e| e.kind != "secret")
        .count())
}

/// État sain de la base (reconstruite seulement si nécessaire).
pub fn fresh() -> rusqlite::Result<usize> {
    let conn = open()?;
    ensure_schema(&conn)?;
    let current_mtime = mtime_of(&util::history_path()).unwrap_or(0);
    let needs_rebuild = stored_mtime(&conn).map(|m| m != current_mtime).unwrap_or(true);
    if needs_rebuild {
        rebuild(&conn)
    } else {
        Ok(conn
            .query_row("SELECT COUNT(*) FROM items_fts", params![], |r| r.get::<_, i64>(0))
            .unwrap_or(0) as usize)
    }
}

/// Construit le fragment MATCH d'une requête utilisateur.
/// - Mot alphanumérique : préfixe (`word *`) — recherche floue par préfixe.
/// - Mot avec caractères spéciaux : phrase exacte (`"mot"`) — le fuzzy
///   scorer en repli (recherche en mémoire) gère les restes.
/// 8 mots max par requête.
fn match_fragment(q: &str) -> String {
    let words: Vec<String> = q
        .split_whitespace()
        .filter(|w| !w.is_empty())
        .take(8)
        .map(|w| {
            let is_simple = !w.is_empty()
                && w.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
            if is_simple && w.chars().all(|c| !c.is_whitespace()) {
                format!("{} *", w)
            } else {
                format!("\"{}\"", w.replace('"', "\"\""))
            }
        })
        .collect();
    words.join(" AND ")
}

/// Requête FTS5 : renvoie les entrées matchant `q`, triées par pertinence.
/// Les résultats sont des Entrées partielles (pas le contenu).
pub fn query(q: &str, limit: usize) -> rusqlite::Result<Vec<IndexEntry>> {
    let fragment = match_fragment(q);
    if fragment.is_empty() {
        return Ok(Vec::new());
    }
    fresh()?; // garantir l'index à jour
    let conn = open()?;
    let mut stmt = conn.prepare(
        "SELECT id, ts, kind, pinned, preview FROM items_fts
         WHERE items_fts MATCH ?1
         ORDER BY bm25(items_fts)
         LIMIT ?2",
    )?;
    let mut rows = stmt.query(params![fragment, limit as i64])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        out.push(IndexEntry {
            id: row.get(0)?,
            ts: row.get(1)?,
            kind: row.get(2)?,
            pinned: row.get::<_, i64>(3)? != 0,
            preview: row.get(4)?,
        });
    }
    Ok(out)
}

/// État de la recherche pour la GUI (nombre d'entrées indexées, âge).
pub fn status() -> String {
    match fresh() {
        Ok(n) => format!("index FTS5 : {} entrées", n),
        Err(e) => format!("index FTS5 indisponible : {}", e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_fragment_prefixes_simple_words_and_quotes_others() {
        assert_eq!(match_fragment("hello world"), "hello * AND world *");
        assert_eq!(match_fragment("foo \"bar\""), "foo * AND \"\"\"bar\"\"\"");
        assert_eq!(match_fragment(""), "");
        // mots alphanumériques avec tiret : préfixe
        assert_eq!(match_fragment("my-tag"), "my-tag *");
    }

    #[test]
    fn match_fragment_limits_words() {
        let q = (1..=20)
            .map(|i| format!("word{}", i))
            .collect::<Vec<_>>()
            .join(" ");
        let fragment = match_fragment(&q);
        // 8 mots au maximum — 8 préfixes « x * »
        assert_eq!(fragment.matches(" *").count(), 8);
        assert_eq!(fragment.matches(" AND ").count(), 7);
    }
}
