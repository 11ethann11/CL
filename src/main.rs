//! Clipstack — presse-papiers local open source pour PC, façon ORTU.
//!
//! Historique local, auto-catégorisation, recherche floue, masquage
//! des secrets, pile de collage, snippets, rétention flexible.
//! Zéro dépendance : std-only, portable macOS / Windows / Linux.
//!
//! Usage : voir `clipstack help`.

// La logique partagée vit dans la crate `clipstack` (lib), aussi utilisée par la GUI.
use clipstack::util;
use clipstack::store;
use clipstack::classify;
use clipstack::search;
use clipstack::stack;
use clipstack::snippets;
use clipstack::secrets;
use clipstack::clipboard;

use std::error::Error;
use std::time::Duration;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("✗ {}", e);
            std::process::exit(2);
        }
    }
}

/// Répartit la commande et renvoie un code de sortie (0 = OK).
fn run(args: &[String]) -> Result<i32, Box<dyn Error>> {
    let Some(cmd) = args.first() else {
        // Sans argument : on tente de lancer la GUI (l'exe principal pour
        // les double-cliquants). Sinon, on affiche l'usage + le hint de build.
        if try_launch_gui() {
            return Ok(0);
        }
        print_usage();
        eprintln!();
        eprintln!("La fenêtre GUI n'a pas été trouvée. Pour l'installer :");
        eprintln!("  cd gui/src-tauri");
        eprintln!("  cargo build --release");
        eprintln!("Puis double-cliquez gui/src-tauri/target/release/clipstack-gui.exe");
        return Ok(0);
    };
    let rest = &args[1..];
    match cmd.as_str() {
        "help" | "--help" | "-h" | "-?" | "?" => {
            print_usage();
            Ok(0)
        }
        "version" | "--version" | "-V" | "-v" => {
            println!("clipstack {} — presse-papiers local en Rust", VERSION);
            Ok(0)
        }
        "watch" | "listen" => cmd_watch(rest),
        "status" => cmd_status(),
        "list" | "ls" => cmd_list(rest),
        "search" | "find" | "grep" => cmd_search(rest),
        "show" | "get" => cmd_show(rest),
        "copy" | "paste" => cmd_copy(rest),
        "pin" => cmd_pin(rest, true),
        "unpin" => cmd_pin(rest, false),
        "delete" | "rm" | "del" => cmd_delete(rest),
        "stack" => cmd_stack(rest),
        "snippets" | "snip" => cmd_snippets(rest),
        "secrets" | "secret" => cmd_secrets(rest),
        "reveal" => cmd_reveal(rest),
        "stats" | "stat" => cmd_stats(),
        "cleanup" | "clean" => cmd_cleanup(rest),
        "demo" => cmd_demo(rest),
        other => {
            eprintln!("✗ commande inconnue : « {} »", other);
            eprintln!();
            print_usage();
            Ok(2)
        }
    }
}

// ---------------------------------------------------------------- usage

/// Tente de lancer l'application GUI `clipstack-gui` (même dossier que le CLI,
/// ou le layout du dépôt `gui/src-tauri/target/release/`).
/// Renvoie true si la GUI a pu être lancée.
fn try_launch_gui() -> bool {
    let gui_bin = if cfg!(windows) { "clipstack-gui.exe" } else { "clipstack-gui" };
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(_) => return false,
    };
    let Some(dir) = exe.parent() else { return false };
    let candidates = [
        dir.join(gui_bin),
        dir.join("..")
            .join("..")
            .join("gui")
            .join("src-tauri")
            .join("target")
            .join("release")
            .join(gui_bin),
    ];
    for cand in &candidates {
        if !cand.exists() {
            continue;
        }
        match std::process::Command::new(cand).spawn() {
            Ok(_child) => {
                println!("✓ Clipstack GUI lancée");
                return true;
            }
            Err(_) => continue,
        }
    }
    false
}

fn print_usage() {
    println!(r#"
Clipstack {} — presse-papiers local open source pour PC (façon ORTU)

Usage : clipstack <commande> [options]

Surveillance & navigation
  watch                        Surveile le presse-papiers en direct (Ctrl-C pour arrêter)
  status                       Vue d'ensemble : nombre d'entrées, etc.
  list [--limit N] [--kind K] [--pinned]
                               Historique récent (K : secret|url|json|shell|code|path|text)
  search <requête> [--limit N] Recherche floue sur le contenu et le préfixe
  show <id>                    Détails + contenu d'une entrée
  copy <id>                    Recopie l'entrée dans le presse-papiers système
  pin <id> / unpin <id>        Épingle / désépingle une entrée
  delete <id> [--yes]          Supprime une entrée (demande confirmation)

Pile de collage (paste stack, façon ORTU)
  stack push <id>              Ajoute à la file de collage
  stack next                   Recopie le 1er clip de la file et le retire
  stack show                   Liste la file
  stack clear [--yes]          Vide la file

Snippets réutilisables
  snippets list                Liste les snippets
  snippets add <nom> <contenu…>   Crée ou met à jour un snippet
  snippets copy <nom>          Recopie un snippet dans le presse-papiers
  snippets delete <nom>        Supprime un snippet

Secrets & statistiques
  secrets                      Liste les secrets détectés (masqués)
  reveal <id>                  Affiche en clair le contenu d'un secret
  stats                        Compteurs par type

Gestion
  cleanup [--age N] [--max-count N] [--dry-run]
                               Purge l'historique (plafond de date/age + nombre)
  demo                         Insère des entrées de démonstration
  help                         Cette page
  version                      Version

Les données sont stockées dans ~/.clipstack (history.log + contents/<id>.txt).
"#, VERSION);
}

// ---------------------------------------------------------- helpers

fn positional(args: &[String]) -> Vec<String> {
    // Ignore les flags (et les valeurs de flags comme --kind, --limit)
    let value_flags = ["--limit", "--kind", "--age", "--max-count"];
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if value_flags.contains(&a.as_str()) {
            i += 2;
            continue;
        }
        if a.starts_with("--") {
            i += 1;
            continue;
        }
        if a.starts_with('-') {
            i += 1;
            continue;
        }
        out.push(a.clone());
        i += 1;
    }
    out
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

/// Renvoie la valeur après un flag (`--flag valeur` ou `--flag=valeur`).
fn take_value(args: &[String], flag: &str) -> Option<String> {
    for i in 0..args.len() {
        if args[i] == flag {
            return args.get(i + 1).cloned();
        }
        let prefix = format!("{}=", flag);
        if let Some(v) = args[i].strip_prefix(&prefix) {
            return Some(v.to_string());
        }
    }
    None
}

fn parse_usize_arg(value: Option<String>, flag: &str, fallback: usize) -> Result<usize, Box<dyn Error>> {
    match value {
        None => Ok(fallback),
        Some(v) => v
            .parse::<usize>()
            .map_err(|_| format!("valeur invalide pour {} : « {} »", flag, v).into()),
    }
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "secret" => "Secret",
        "url" => "URL",
        "json" => "JSON",
        "shell" => "Shell",
        "code" => "Code",
        "path" => "Chemin",
        _ => "Texte",
    }
}

fn kind_icon(kind: &str) -> &'static str {
    match kind {
        "secret" => "🔒",
        "url" => "🔗",
        "json" => "📦",
        "shell" => "$",
        "code" => "</>",
        "path" => "📁",
        _ => "T",
    }
}

fn validate_kind(kind: &str) -> Result<&'static str, Box<dyn Error>> {
    let k = kind.to_lowercase();
    match k.as_str() {
        "secret" | "url" | "json" | "shell" | "code" | "path" | "text" => Ok(match k.as_str() {
            "secret" => "secret",
            "url" => "url",
            "json" => "json",
            "shell" => "shell",
            "code" => "code",
            "path" => "path",
            _ => "text",
        }),
        _ => Err(
            format!(
                "type inconnu : « {} ». Définis K parmi : secret|url|json|shell|code|path|text",
                kind
            )
            .into(),
        ),
    }
}

// ------------------------------------------------------------- watch

fn cmd_watch(_args: &[String]) -> Result<i32, Box<dyn Error>> {
    println!("clipstack watch — surveillance du presse-papiers");
    println!("backend : {}", clipboard::install_hint());
    println!("(Ctrl-C pour arrêter)");
    println!();

    let mut last: Option<String> = None;
    loop {
        std::thread::sleep(Duration::from_millis(500));
        match clipboard::read_clipboard() {
            Ok(Some(text)) => {
                if last.as_deref() == Some(text.as_str()) {
                    continue;
                }
                if text.trim().is_empty() || text.chars().count() < 2 {
                    continue;
                }
                let kind = classify::classify(&text);
                let kind_label = kind.label().to_string();
                let kind_str = kind.as_str().to_string();
                let is_secret = kind == classify::Kind::Secret;
                match store::add_entry(&kind_str, &text) {
                    Ok(_id) => {
                        let preview = util::one_line_preview(&text, 110);
                        let masked = if is_secret {
                            secrets::format_secret_line("", &preview)
                        } else {
                            preview
                        };
                        println!("[new] {}  {}", kind_label, masked);
                    }
                    Err(e) => eprintln!("[store] échec : {}", e),
                }
                last = Some(text);
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!("[clipboard] {}", e);
                eprintln!("[clipboard] {}", clipboard::install_hint());
                std::thread::sleep(Duration::from_secs(2));
            }
        }
    }
}

// ------------------------------------------------------------ status / list

fn cmd_status() -> Result<i32, Box<dyn Error>> {
    let entries = store::load_entries()?;
    let pinned = entries.iter().filter(|e| e.pinned).count();
    let secrets = entries.iter().filter(|e| e.kind == "secret").count();
    println!("clipstack v{} — presse-papiers local", VERSION);
    println!("  entrées : {} (épinglées : {}, secrets : {})", entries.len(), pinned, secrets);
    if let Some(newest) = entries.first() {
        println!("  récent : {} · {}", util::fmt_datetime(newest.ts), newest.preview);
    }
    Ok(0)
}

fn cmd_list(args: &[String]) -> Result<i32, Box<dyn Error>> {
    let limit = parse_usize_arg(take_value(args, "--limit"), "--limit", 20)?;
    let kind_filter = take_value(args, "--kind").map(|k| validate_kind(&k)).transpose()?;
    let pinned_only = has_flag(args, "--pinned");

    let entries = store::load_entries()?;
    let mut filtered: Vec<&store::Entry> = entries
        .iter()
        .filter(|e| !pinned_only || e.pinned)
        .collect();
    if let Some(k) = &kind_filter {
        filtered.retain(|e| e.kind.as_str() == *k);
    }
    filtered.truncate(limit);

    if filtered.is_empty() {
        println!("Historique vide pour ces critères.");
        return Ok(0);
    }
    println!("Historique ({} entrées affichées) :", filtered.len());
    for e in filtered {
        let pin = if e.pinned { "📌" } else { "  " };
        let ts = util::fmt_datetime(e.ts);
        let preview = if e.kind == "secret" {
            secrets::format_secret_line("", &e.preview)
        } else {
            e.preview.clone()
        };
        println!(" {} {:<9} {}  {} {}", pin, &e.id, ts, kind_icon(&e.kind), preview);
    }
    Ok(0)
}

// ------------------------------------------------------------ search

fn cmd_search(args: &[String]) -> Result<i32, Box<dyn Error>> {
    let query = positional(args).first().cloned().ok_or("usage: search <requête> [--limit N]")?;
    let limit = parse_usize_arg(take_value(args, "--limit"), "--limit", 20)?;
    let now = util::now_unix();

    let entries = store::load_entries()?;
    let mut scored: Vec<(&store::Entry, i32)> = entries
        .iter()
        .filter_map(|e| {
            let age = (now - e.ts).max(0) as u32 / 86400;
            search::fuzzy_score(&query, &e.preview, age).map(|s| (e, s))
        })
        .collect();
    scored.sort_by(|a, b| b.1.cmp(&a.1));
    scored.truncate(limit);

    if scored.is_empty() {
        println!("Aucun résultat pour « {} »", query);
        return Ok(0);
    }
    println!("Résultats pour « {} » ({}) :", query, scored.len());
    for (i, (e, score)) in scored.iter().enumerate() {
        let ts = util::fmt_datetime(e.ts);
        let preview = if e.kind == "secret" {
            secrets::format_secret_line("", &e.preview)
        } else {
            e.preview.clone()
        };
        println!(" {:>2}. [{}] {} — {}", i + 1, score, ts, preview);
    }
    Ok(0)
}

// ------------------------------------------------------------ show/copy/pin/delete

fn find_entry_or_fail(entries: &[store::Entry], id: &str) -> Result<usize, Box<dyn Error>> {
    store::find_index(entries, id).map_err(|e| e.into())
}

fn cmd_show(args: &[String]) -> Result<i32, Box<dyn Error>> {
    let id = positional(args)
        .first()
        .cloned()
        .ok_or("usage: show <id>")?;
    let entries = store::load_entries()?;
    let idx = find_entry_or_fail(&entries, &id)?;
    let e = &entries[idx];

    println!("entrée : {}", e.id);
    println!("créé   : {}", util::fmt_datetime(e.ts));
    println!("type    : {}", kind_label(&e.kind));
    println!("épinglé : {}", if e.pinned { "oui" } else { "non" });
    println!();

    let content = store::get_content(&e.id).unwrap_or_default();
    if e.kind == "secret" {
        println!("⚠ content chiffré-masqué (kind=secret) :");
        println!("  {}", secrets::format_secret_line(&e.id, &e.preview));
        println!();
        println!("Utiliser `clipstack reveal {}` pour voir le contenu exact.", e.id);
    } else {
        println!("{}", content);
    }
    Ok(0)
}

fn cmd_copy(args: &[String]) -> Result<i32, Box<dyn Error>> {
    let id = positional(args)
        .first()
        .cloned()
        .ok_or("usage: copy <id>")?;
    let entries = store::load_entries()?;
    let idx = find_entry_or_fail(&entries, &id)?;
    let e = &entries[idx];
    let content = store::get_content(&e.id)?;
    clipboard::write_clipboard(&content)
        .map_err(|e| format!("{}. {}", e, clipboard::install_hint()))?;
    println!("✓ Copié vers le presse-papiers — {} ({})", kind_label(&e.kind), e.id);
    Ok(0)
}

fn cmd_pin(args: &[String], pin: bool) -> Result<i32, Box<dyn Error>> {
    let id = positional(args)
        .first()
        .cloned()
        .ok_or("usage: pin <id>")?;

    let e = store::set_pin(&id, pin)?;
    println!("✓ Entrée {} — {}", &e.id, if pin { "épinglée" } else { "désépinglée" });
    Ok(0)
}

fn cmd_delete(args: &[String]) -> Result<i32, Box<dyn Error>> {
    let id = positional(args)
        .first()
        .cloned()
        .ok_or("usage: delete <id> [--yes]")?;
    let yes = has_flag(args, "--yes");
    let entries = store::load_entries()?;
    let idx = find_entry_or_fail(&entries, &id)?;
    let e = entries[idx].clone();

    if !yes {
        eprintln!("Supprimer « {} » ({}) — confirmer ? [y/N]", e.preview, e.id);
        let mut line = String::new();
        match std::io::stdin().read_line(&mut line) {
            Ok(_) => {
                let l = line.trim().to_lowercase();
                if l != "y" && l != "oui" {
                    println!("Annulé.");
                    return Ok(0);
                }
            }
            Err(e) => return Err(e.into()),
        }
    }

    let removed = store::delete_entry(&id)?;
    println!("✓ Supprimé : {} [{}] {}", removed.id, removed.kind, removed.preview);
    Ok(0)
}

// ------------------------------------------------------------ stack

fn cmd_stack(args: &[String]) -> Result<i32, Box<dyn Error>> {
    let sub = positional(args).first().cloned();
    match sub.as_deref() {
        Some("push") => {
            let id = positional(args).get(1).cloned().ok_or("usage: stack push <id>")?;
            let entries = store::load_entries()?;
            let _ = find_entry_or_fail(&entries, &id)?;
            stack::push_stack(&id)?;
            let n = stack::stack_len()?;
            println!("✓ Entrée ajoutée à la file de collage ({} éléments)", n);
            Ok(0)
        }
        Some("next") => {
            let queue = stack::pop_stack()?;
            match queue {
                Some(id) => {
                    let entries = store::load_entries()?;
                    let idx = find_entry_or_fail(&entries, &id)?;
                    let e = &entries[idx];
                    let content = store::get_content(&e.id)?;
                    clipboard::write_clipboard(&content)
                        .map_err(|err| format!("{}. {}", err, clipboard::install_hint()))?;
                    println!("✓ Copié (file) : {}", kind_label(&e.kind));
                    Ok(0)
                }
                None => {
                    println!("File vide — aucune entrée à coller.");
                    Ok(0)
                }
            }
        }
        Some("show") | None => {
            let queue = stack::list_queue()?;
            if queue.is_empty() {
                println!("File de collage vide.");
                return Ok(0);
            }
            let entries = store::load_entries()?;
            println!("File de collage ({} éléments) :", queue.len());
            for (i, id) in queue.iter().enumerate() {
                let (kind, preview) = match find_entry_or_fail(&entries, id) {
                    Ok(idx) => (entries[idx].kind.clone(), entries[idx].preview.clone()),
                    Err(_) => ("?".to_string(), "(entrée supprimée)".to_string()),
                };
                println!("  {:>2}. {}  {}", i + 1, kind, preview);
            }
            Ok(0)
        }
        Some("clear") => {
            let yes = has_flag(args, "--yes");
            if !yes {
                eprintln!("Vider la file de collage ? [y/N]");
                let mut line = String::new();
                match std::io::stdin().read_line(&mut line) {
                    Ok(_) => {
                        let l = line.trim().to_lowercase();
                        if l != "y" && l != "oui" {
                            println!("Annulé.");
                            return Ok(0);
                        }
                    }
                    Err(e) => return Err(e.into()),
                }
            }
            stack::clear_stack()?;
            println!("✓ File de collage vidée.");
            Ok(0)
        }
        Some(other) => Err(format!("sous-commande inconnue : « {} » (push|next|show|clear)", other).into()),
    }
}

// ------------------------------------------------------------ snippets

fn cmd_snippets(args: &[String]) -> Result<i32, Box<dyn Error>> {
    let sub = positional(args).first().cloned();
    match sub.as_deref() {
        Some("list") => {
            let names = snippets::list_snippets()?;
            if names.is_empty() {
                println!("Aucun snippet.");
                return Ok(0);
            }
            println!("Snippets ({}) :", names.len());
            for n in names {
                let content = snippets::get_snippet(&n)?.unwrap_or_default();
                println!("  {}  — {}", n, util::one_line_preview(&content, 90));
            }
            Ok(0)
        }
        Some("add") => {
            let pos = positional(args);
            let name = pos.get(1).cloned().ok_or("usage: snippets add <nom> <contenu…>")?;
            let content = pos.get(2..).map(|s| s.join(" ")).unwrap_or_default();
            if content.trim().is_empty() {
                return Err("content vide : snippets add <nom> <contenu…>".into());
            }
            snippets::add_snippet(&name, &content)?;
            println!("✓ Snippet « {} » créé ({} caractères)", name, content.chars().count());
            Ok(0)
        }
        Some("copy") => {
            let name = positional(args)
                .get(1)
                .cloned()
                .ok_or("usage: snippets copy <nom>")?;
            let content = snippets::get_snippet(&name)?
                .ok_or(format!("snippet « {} » introuvable", name))?;
            clipboard::write_clipboard(&content)
                .map_err(|e| format!("{}. {}", e, clipboard::install_hint()))?;
            println!("✓ Snippet « {} » copié", name);
            Ok(0)
        }
        Some("delete") | Some("del") => {
            let name = positional(args)
                .get(1)
                .cloned()
                .ok_or("usage: snippets delete <nom>")?;
            if snippets::delete_snippet(&name)? {
                println!("✓ Snippet « {} » supprimé", name);
            } else {
                println!("Snippet « {} » introuvable (ou déjà supprimé).", name);
            }
            Ok(0)
        }
        Some("help") | None => {
            println!("usage : snippets list | add <nom> <contenu…> | copy <nom> | delete <nom>");
            Ok(0)
        }
        Some(other) => Err(format!("sous-commande inconnue : « {} »", other).into()),
    }
}

// ------------------------------------------------------------ secrets

fn cmd_secrets(args: &[String]) -> Result<i32, Box<dyn Error>> {
    let _ = args;
    let entries = store::load_entries()?;
    let secrets: Vec<&store::Entry> = entries.iter().filter(|e| e.kind == "secret").collect();
    if secrets.is_empty() {
        println!("Aucun secret détecté.");
        return Ok(0);
    }
    println!("Secrets détectés ({}) — masqués en affichage :", secrets.len());
    for e in secrets {
        println!("  {} {}  {}", &e.id, util::fmt_datetime(e.ts), secrets::format_secret_line(&e.id, &e.preview));
    }
    println!();
    println!("Voir en clair : `clipstack reveal <id>`");
    Ok(0)
}

fn cmd_reveal(args: &[String]) -> Result<i32, Box<dyn Error>> {
    let id = positional(args)
        .first()
        .cloned()
        .ok_or("usage: reveal <id>")?;
    let entries = store::load_entries()?;
    let idx = find_entry_or_fail(&entries, &id)?;
    let e = &entries[idx];
    let content = store::get_content(&e.id)?;
    println!("{}", secrets::reveal_warning());
    println!("{}", content);
    Ok(0)
}

// ------------------------------------------------------------ stats

fn cmd_stats() -> Result<i32, Box<dyn Error>> {
    let entries = store::load_entries()?;
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for e in &entries {
        *counts.entry(e.kind.clone()).or_insert(0) += 1;
    }
    let pinned = entries.iter().filter(|e| e.pinned).count();

    println!("Statistiques clipstack v{}", VERSION);
    println!("  entrées total : {}", entries.len());
    println!("  épinglées     : {}", pinned);
    if let (Some(oldest), Some(newest)) = (entries.last(), entries.first()) {
        println!("  du            : {}", util::fmt_datetime(oldest.ts));
        println!("  au            : {}", util::fmt_datetime(newest.ts));
    }
    println!();
    println!("par type :");
    for (kind, n) in &counts {
        println!("  {:<10} {:>5}  {}", kind_label(kind), n, kind_icon(kind));
    }
    Ok(0)
}

// ------------------------------------------------------------ cleanup

fn cmd_cleanup(args: &[String]) -> Result<i32, Box<dyn Error>> {
    let dry = has_flag(args, "--dry-run");
    let max_age: Option<i64> = take_value(args, "--age")
        .map(|v| v.parse::<i64>().map_err(|_| format!("--age invalide : « {} »", v)))
        .transpose()?;
    let max_count = parse_usize_arg(take_value(args, "--max-count"), "--max-count", 500)?;

    let (removed, _) = store::apply_cleanup(max_age, max_count, dry)?;
    if removed.is_empty() {
        println!("Rien à purger.");
        return Ok(0);
    }
    println!(
        "{} {} entrées (age max : {}, plafond : {})",
        if dry { "[dry-run] ne rien supprimer" } else { "Supprimé(es)" },
        removed.len(),
        max_age.map(|d| format!("{} jours", d)).unwrap_or_else(|| "illimité".to_string()),
        max_count
    );
    for e in &removed {
        println!("  - {} [{}] {}", util::fmt_datetime(e.ts), e.kind, e.preview);
    }
    if dry {
        println!("(mode --dry-run : rien supprimé, ré-exécutez sans --dry-run pour appliquer)");
    }
    Ok(0)
}

// ------------------------------------------------------------ demo

fn cmd_demo(_args: &[String]) -> Result<i32, Box<dyn Error>> {
    let demo: Vec<(&str, &str)> = vec![
        ("url", "https://ortu.abhijithpsubash.com/"),
        ("json", "{\"name\": \"clipstack\", \"version\": \"0.1.0\", \"featured\": \"search\"}"),
        ("secret", "AKIAFAKEEXAMPLE001JEXAMPLE — clé de démonstration factice"),
        ("shell", "$ git status && echo 'tout est prêt'"),
        ("code", "fn main() { println!(\"Hello, clipstack !\"); }"),
        ("path", "/home/user/project/Cargo.toml"),
        ("text", "Bonjour depuis clipstack — gestionnaire de presse-papiers en Rust"),
    ];
    let mut added = 0;
    for (kind, content) in demo {
        match store::add_entry(kind, content) {
            Ok(_) => added += 1,
            Err(e) => eprintln!("[skip] {} : {}", kind, e),
        }
    }
    println!("✓ {} entrées de démonstration ajoutées.", added);
    Ok(0)
}
