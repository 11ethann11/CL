//! Clipstack — presse-papiers local et open source pour PC, façon ORTU.
//!
//! Cette crate expose la logique cœur (historique, classification, recherche,
//! pile de collage, snippets, masquage des secrets, accès au presse-papiers)
//! pour la réutiliser :
//! - dans le CLI (`src/main.rs`),
//! - et dans la GUI Tauri (`gui/src-tauri/src/main.rs`).

pub mod util;
pub mod store;
pub mod classify;
pub mod search;
pub mod stack;
pub mod snippets;
pub mod secrets;
pub mod clipboard;
