//! ClipBoardRS — presse-papiers local et open source pour PC, façon ORTU.
//!
//! Cette crate expose la logique cœur (historique, classification, recherche,
//! pile de collage, snippets, masquage des secrets, accès au presse-papiers),
//! utilisée par la GUI Tauri (`gui/src-tauri/src/main.rs`).

pub mod util;
pub mod store;
pub mod classify;
pub mod search;
pub mod index;
pub mod stack;
pub mod snippets;
pub mod secrets;
pub mod clipboard;
