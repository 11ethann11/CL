//! Recherche fuzzy sur les entrées : correspondance en sous-séquence
//! avec bonus pour la proximité et la récence. Déterministe (std-only).

/// Score de correspondance. Retourne `None` si aucun match de sous-séquence.
pub fn fuzzy_score(query: &str, text: &str, age_days: u32) -> Option<i32> {
    let q = query.trim().to_lowercase();
    let t = text.trim().to_lowercase();
    if q.is_empty() || t.is_empty() {
        return None;
    }

    let mut score = 0i32;
    if t == q {
        score += 300;
    } else if t.contains(&q) {
        score += 100;
    }
    if t.starts_with(&q) {
        score += 40;
    }

    // Sous-séquence gloutonne
    let qp: Vec<char> = q.chars().collect();
    let tp: Vec<char> = t.chars().collect();
    let mut ti = 0usize;
    let mut pos: Vec<usize> = Vec::with_capacity(qp.len());
    for qc in &qp {
        let mut found = None;
        while ti < tp.len() {
            if tp[ti] == *qc {
                found = Some(ti);
                break;
            }
            ti += 1;
        }
        let p = found?;
        pos.push(p);
        ti = p + 1;
    }

    // Bonus de proximité : 10 points par paire de caractères consécutifs
    let mut consecutive_bonus = 0i32;
    for i in 1..pos.len() {
        if pos[i] == pos[i - 1] + 1 {
            consecutive_bonus += 10;
        }
    }
    score += 20 + pos.len() as i32 * 3 + consecutive_bonus;

    // Bonus de récence
    score += (50i32 - age_days as i32 * 2).max(0);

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
}
