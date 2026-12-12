//! Secrets : détection (dans classify.rs) et masquage à l'affichage.
//! Aucun stockage en clair : le contenu brut reste dans `contents/`
//! mais n'est jamais affiché sans commande explicite `reveal`.

use crate::util;

/// Liste les entrée comme un tableau d'id + label lisible pour le CLI.
pub fn format_secret_line(id: &str, preview: &str) -> String {
    format!("  {:<12} {}", id, util::mask_secret(preview))
}

/// Message d'avertissement affiché lors d'un `reveal` explicite.
pub fn reveal_warning() -> &'static str {
    "⚠  Le contenu ci-dessous est un secret : ne le partagez pas."
}
