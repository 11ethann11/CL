//! Recherche fuzzy sur les entrées : sous-séquence avec bonus de pertinence —
//! phrase exacte > sous-chaîne > sous-séquence. Multi-mots : chaque mot doit
//! matcher (dans un ordre quelconque). Bonus pour les frontières de mots et la
//! récence. Déterministe (std-only).

fn is_word_separator(c: char) -> bool {
    matches!(c, ' ' | '-' | '_' | '.' | ',' | ':' | ';' | '/' | '\\' | '(' | ')' | '[' | ']' | '{' | '}' | '“' | '”' | '‘' | '’')
}

/// Score d'un mot isolé (substring ou sous-séquence gloutonne).
/// Renvoie `None` si le mot ne match pas du tout.
fn word_score(word: &str, text: &str) -> Option<i32> {
    if word.is_empty() {
        return Some(0);
    }

    // Sous-chaîne : la plus forte preuve. Plus on match au début / après un
    // séparateur, mieux c'est.
    if let Some(pos) = text.find(word) {
        // Phrase exacte / préfixe — bonus maximal
        if text.starts_with(word) {
            return Some(130);
        }
        let mut s = 50 + word.chars().count() as i32 * 3;
        if pos == 0 {
            s += 30;
        }
        if pos > 0 {
            let prev = text[..pos].chars().last().unwrap();
            if is_word_separator(prev) {
                s += 20;
            }
        }
        return Some(s);
    }

    // Sous-séquence de caractères gloutonnes.
    let chars: Vec<char> = text.chars().collect();
    let mut ti = 0usize;
    let mut positions = Vec::with_capacity(word.chars().count());
    for ch in word.chars() {
        let mut found = None;
        while ti < chars.len() {
            if chars[ti] == ch {
                found = Some(ti);
                break;
            }
            ti += 1;
        }
        let p = found?;
        positions.push(p);
        ti = p + 1;
    }

    let mut s = positions.len() as i32 * 6;
    // Bonus frontières de mots
    for &p in &positions {
        if p == 0 || is_word_separator(chars[p - 1]) {
            s += 8;
        }
    }
    // Bonus de consécutivité (+10 par paire voisine)
    for i in 1..positions.len() {
        if positions[i] == positions[i - 1] + 1 {
            s += 10;
        }
    }
    Some(s)
}

/// Score de correspondance. Retourne `None` si aucun match.
/// `age_days` : âge de l'entrée (bon score pour les récences fraîches).
pub fn fuzzy_score(query: &str, text: &str, age_days: u32) -> Option<i32> {
    let q = query.trim().to_lowercase();
    let t = text.trim().to_lowercase();
    if q.is_empty() || t.is_empty() {
        return None;
    }

    let mut score = 0i32;

    // Phrase exacte → bonus massif
    if t == q {
        score += 400;
    } else if t.contains(&q) {
        // Phrase entière comme sous-chaîne → bonus fort (mais moins que l'exact)
        score += 160;
    }

    // Chaque mot doit matcher (dans un ordre quelconque)
    let mut word_count = 0usize;
    for word in q.split_whitespace() {
        score += word_score(word, &t)?;
        word_count += 1;
    }
    if word_count == 0 {
        return None;
    }

    // Bonus de récence (amorti après 30 jours)
    score += (60i32 - age_days as i32 * 2).max(0);

    Some(score)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_match_wins() {
        let a = fuzzy_score("hello", "hello world", 0).unwrap();
        let b = fuzzy_score("hello", "a long text with hello in the middle and more", 0).unwrap();
        assert!(a > b, "exact ({}) should beat fuzzy ({})", a, b);
    }

    #[test]
    fn non_match_returns_none() {
        assert_eq!(fuzzy_score("zzz", "hello world", 0), None);
    }

    #[test]
    fn substring_beats_pure_subsequence() {
        let contains = fuzzy_score("hello", "the hello world", 0).unwrap();
        let fuzzy = fuzzy_score("hello", "h e l l o x", 0).unwrap();
        assert!(contains > fuzzy);
    }

    #[test]
    fn recency_boosts_score() {
        let new_clip = fuzzy_score("hello", "hello world", 0).unwrap();
        let old_clip = fuzzy_score("hello", "hello world", 40).unwrap();
        assert!(new_clip > old_clip);
    }

    #[test]
    fn empty_returns_none() {
        assert_eq!(fuzzy_score("", "hello", 0), None);
        assert_eq!(fuzzy_score("hello", "", 0), None);
    }

    #[test]
    fn multiword_requires_all_words() {
        // "foo bar" doit matcher tous les deux mots
        assert!(fuzzy_score("foo bar", "foo and bar and baz", 0).is_some());
        // un mot seul ne suffit pas
        assert_eq!(fuzzy_score("foo nonexistent", "foo and bar", 0), None);
    }

    #[test]
    fn boundary_bonus_beats_inner_match() {
        // « hello » en début de texte vaut mieux qu'au milieu
        let start = fuzzy_score("hello", "hello world", 0).unwrap();
        let mid = fuzzy_score("hello", "a long text with hello in the middle and more", 0).unwrap();
        assert!(start > mid);
    }
}
