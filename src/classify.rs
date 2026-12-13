//! Auto-catégorisation des clips (façon ORTU) : URL, Code, JSON, Shell,
//! Secrets, Chemin, Texte. Triées avec une logique prudente :
//! les secrets sont identifiés EN PREMIER (masked before display).
//! Aucun regex : des heuristiques std, déterministes et testables.

/// Catégorie d'un clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Secret,
    Color,
    Url,
    Json,
    Shell,
    Code,
    Path,
    Text,
}

impl Kind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Kind::Secret => "secret",
            Kind::Color => "color",
            Kind::Url => "url",
            Kind::Json => "json",
            Kind::Shell => "shell",
            Kind::Code => "code",
            Kind::Path => "path",
            Kind::Text => "text",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Kind::Secret => "Secret",
            Kind::Color => "Couleur",
            Kind::Url => "URL",
            Kind::Json => "JSON",
            Kind::Shell => "Shell",
            Kind::Code => "Code",
            Kind::Path => "Chemin",
            Kind::Text => "Texte",
        }
    }
}

/// Détecte une chaîne "secret-like" : préfixe connu + longueur, ou ligne
/// "mot_clé = valeur" (mot de passe, token, api key...).
fn looks_like_secret(t: &str) -> bool {
    let trimmed = t.trim();
    let low = trimmed.to_lowercase();

    // AWS access key : AKIA + 16 majuscules/chiffres (sensible à la casse)
    if let Some(at) = trimmed.find("AKIA") {
        let rest = &trimmed[at + 4..];
        let chars: Vec<char> = rest.chars().collect();
        if chars.len() >= 16
            && chars[..16].iter().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        {
            return true;
        }
    }
    // Google API key : AIza + 35 caractères alphanumériques/signes
    if let Some(at) = trimmed.find("AIza") {
        let rest = &trimmed[at + 4..];
        let chars: Vec<char> = rest.chars().collect();
        if chars.len() >= 35
            && chars[..35].iter().all(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        {
            return true;
        }
    }

    // Préfixes connus (tokens LLM/API, GitHub, Stripe, Slack), minuscules
    for prefix in [
        "sk-",          // OpenAI / Anthropic / autres tokens LLM
        "sk_live_",    // Stripe
        "sk_test_",    // Stripe test
        "ghp_",        // GitHub PAT (classic)
        "github_pat_", // GitHub PAT (fine-grained)
        "xoxb-",       // Slack bot
        "xoxp-",       // Slack user
        "xoxa-",       // Slack user (old)
    ] {
        if let Some(at) = low.find(prefix) {
            let rest = &low[at + prefix.len()..];
            let is_token = rest
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.');
            if is_token && rest.chars().count() >= 12 {
                return true;
            }
        }
    }

    if low.contains("-----begin") && low.contains("private key") {
        return true;
    }

    if low.contains("bearer ") {
        let at = low.find("bearer ").unwrap();
        let rest = &low[at + "bearer ".len()..];
        if rest.trim().chars().count() >= 20 {
            return true;
        }
    }

    // "mot_clé = valeur" ou "mot_clé: valeur" (au moins 8 caractères de valeur)
    for kw in [
        "password",
        "passwd",
        "token",
        "secret",
        "api_key",
        "api-key",
        "access_key",
        "access-key",
        "secret_key",
        "private_key",
        "client_secret",
        "apikey",
    ] {
        if let Some(at) = low.find(kw) {
            let mut rest = low[at + kw.len()..].trim_start().to_string();
            rest = rest.trim_start_matches(|c: char| c == ':' || c == '=' || c == '"' || c == '\'' || c == ' ').to_string();
            let value = rest.split(|c: char| c.is_whitespace()).next().unwrap_or("").trim_matches(|c| c == '"' || c == '\'' || c == ',' || c == ';');
            if value.len() >= 8 {
                return true;
            }
        }
    }

    false
}

fn looks_like_url(t: &str) -> bool {
    let low = t.to_lowercase();
    let trimmed = low.trim();
    trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("ftp://")
        || trimmed.starts_with("ssh://")
        || trimmed.starts_with("file://")
        || trimmed.starts_with("www.")
}

/// Vérifie que la chaîne ressemble à du JSON (équilibrage des accolades,
/// en respectant les chaînes et échappements). Étant une heuristique,
/// les chaînes inhabituelles sont tolérées.
fn looks_like_json(t: &str) -> bool {
    let trimmed = t.trim();
    if !(trimmed.starts_with('{') || trimmed.starts_with('[')) {
        return false;
    }
    let mut depth = 0i32;
    let mut in_str = false;
    let mut escape = false;
    for c in trimmed.chars() {
        if in_str {
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '{' | '[' => depth += 1,
            '}' | ']' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => {}
        }
    }
    if in_str || depth != 0 {
        return false;
    }
    // Contenu significatif : contient au moins ':' ou ',' ou est vide
    if trimmed == "{}" || trimmed == "[]" || trimmed == "\"\"" {
        return true;
    }
    trimmed.contains(':') || trimmed.contains(',') || trimmed.len() == 2
}

fn looks_like_path(t: &str) -> bool {
    let trimmed = t.trim();
    if trimmed.is_empty() || trimmed.len() > 300 {
        return false;
    }
    let low = trimmed.to_lowercase();
    if trimmed.starts_with('/')
        || trimmed.starts_with("~/")
        || trimmed.starts_with("./")
        || trimmed.starts_with("../")
        || trimmed.starts_with("\\\\")
        || low.starts_with("file://")
    {
        return true;
    }
    // Windows : drive letter
    if trimmed.len() >= 3
        && trimmed.as_bytes()[0].is_ascii_alphabetic()
        && trimmed.as_bytes()[1] == b':'
        && (trimmed.as_bytes()[2] == b'\\' || trimmed.as_bytes()[2] == b'/')
    {
        return true;
    }
    // Fichier à extension reconnue, avec un séparateur de chemin ou un fichier simple
    let last = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed);
    if let Some(dot) = last.rfind('.') {
        let ext = &last[dot + 1..];
        let known_ext = [
            "txt", "rs", "py", "json", "md", "yaml", "yml", "toml", "sh", "js", "ts",
            "go", "html", "css", "png", "jpg", "jpeg", "pdf", "zip", "log", "sql",
            "ini", "cfg", "xml", "csv", "docx", "xlsx", "kt", "rb", "c", "h",
        ];
        if known_ext.contains(&ext) && (trimmed.contains('/') || trimmed.contains('\\')) {
            return true;
        }
        // simple fichier dans le cwd (sans chemin)
        if known_ext.contains(&ext)
            && !trimmed.contains(' ')
            && !trimmed.contains(':')
        {
            return true;
        }
    }
    false
}

fn looks_like_shell(t: &str) -> bool {
    let trimmed = t.trim();
    if trimmed.len() > 400 {
        return false;
    }
    let low = trimmed.to_lowercase();
    // Petits préfixes d'invitations
    for prefix in [
        "$ ", "# ", "> ", "sudo ", "git ", "cd ", "rm ", "ls ", "pwd ", "cargo ",
        "npm ", "python ", "pip ", "curl ", "wget ", "mkdir ", "cp ", "mv ", "cat ",
        "echo ", "export ", "which ", "chmod ", "nano ", "vi ", "apt ", "brew ",
    ] {
        if low.starts_with(prefix) {
            return true;
        }
    }
    if (trimmed.contains("&&") || trimmed.contains("||"))
        && (trimmed.contains("cd ")
            || trimmed.contains("rm ")
            || trimmed.contains("mkdir ")
            || trimmed.contains("git ")
            || trimmed.contains("cargo ")
            || trimmed.contains("npm ")
            || trimmed.contains("python ")
            || trimmed.contains("pip ")
            || trimmed.contains("curl ")
            || trimmed.contains("wget ")
            || trimmed.contains("echo ")
            || trimmed.contains("cat "))
    {
        return true;
    }
    // "commande | autre" sans espaces excessifs : pipe + mot-clé
    if trimmed.contains('|')
        && (trimmed.contains("grep ")
            || trimmed.contains("sort ")
            || trimmed.contains("head ")
            || trimmed.contains("tail ")
            || trimmed.contains("wc ")
            || trimmed.contains("find "))
    {
        return true;
    }
    false
}

fn looks_like_code(t: &str) -> bool {
    let trimmed = t.trim();
    if trimmed.len() < 25 {
        return false;
    }
    let low = trimmed.to_lowercase();
    if !(trimmed.contains('{') || trimmed.contains('(')) {
        return false;
    }
    for marker in [
        "fn ",
        "let ",
        "def ",
        "class ",
        "function ",
        "const ",
        "package ",
        "import ",
        "fn main",
        "pub ",
        "use ",
        "#include",
        "int ",
        "void ",
        "var ",
        "let mut",
        "namespace ",
        "def main",
        "public class",
        "private ",
        "public ",
        "impl ",
        "pub fn",
        "match ",
        "fn main()",
        "main()",
    ] {
        if low.contains(marker) {
            return true;
        }
    }
    // 2+ points-virgules ET un '{' → plutôt du code
    if trimmed.matches(';').count() >= 2 && trimmed.contains('{') {
        return true;
    }
    false
}

/// Teste si un caractère est acceptable dans un appel colorimé
/// (hex, rgb, hsl, hwb, lab, lch, oklch, oklab — pas de parenthèses
/// non équilibrées côté contenu).
fn is_color_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || c == ' '
        || c == '.'
        || c == ','
        || c == '%'
        || c == '/'
        || c == '-'
        || c == '+'
        || c == '('
        || c == ')'
}

/// Détecte une chaîne "couleur" : hex (#rgb / #rgba / #rrggbb / #rrggbbaa)
/// ou fonction couleur (rgb, rgba, hsl, hsla, hwb, lab, lch, oklch, oklab).
/// Pattern strict : le contenu entre parenthèses doit être valide et
/// équilibré.
fn looks_like_color(t: &str) -> bool {
    let trimmed = t.trim();
    if trimmed.is_empty() || trimmed.len() > 120 {
        return false;
    }
    // Hex
    if let Some(rest) = trimmed.strip_prefix('#') {
        return matches!(rest.len(), 3 | 4 | 6 | 8)
            && rest.chars().all(|c| c.is_ascii_hexdigit());
    }
    // Fonctions couleur (whole-string match)
    let low = trimmed.to_lowercase();
    for prefix in [
        "oklch(", "oklab(", "rgb(", "rgba(", "hsl(", "hsla(", "hwb(", "lab(", "lch(",
    ] {
        if !low.starts_with(prefix) || !low.ends_with(')') {
            continue;
        }
        let mut depth = 0i32;
        let mut saw_digit = false;
        for c in trimmed.chars() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth < 0 {
                        return false;
                    }
                }
                _ if !is_color_char(c) => return false,
                _ => {}
            }
            if c.is_ascii_digit() {
                saw_digit = true;
            }
        }
        if depth == 0 && saw_digit {
            return true;
        }
    }
    false
}

/// Catégorise un contenu selon une priorité stable.
pub fn classify(content: &str) -> Kind {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Kind::Text;
    }
    // Secrets en premier : visés pour le masquage.
    if looks_like_secret(trimmed) {
        return Kind::Secret;
    }
    // Couleurs : pattern strict, très spécifique (hex / fonctions couleur).
    if looks_like_color(trimmed) {
        return Kind::Color;
    }
    if looks_like_url(trimmed) {
        return Kind::Url;
    }
    if looks_like_json(trimmed) {
        return Kind::Json;
    }
    if looks_like_shell(trimmed) {
        return Kind::Shell;
    }
    if looks_like_path(trimmed) {
        return Kind::Path;
    }
    if looks_like_code(trimmed) {
        return Kind::Code;
    }
    Kind::Text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_url() {
        assert_eq!(classify("https://www.google.com"), Kind::Url);
        assert_eq!(classify("www.example.org/page"), Kind::Url);
    }

    #[test]
    fn classifies_secrets_first() {
        assert_eq!(classify("sk-abcdefghijklmnopqrstuvwxyz123456"), Kind::Secret);
        assert_eq!(classify("AKIAIOSFODNN7EXAMPLE"), Kind::Secret);
        assert_eq!(classify("password=supersecretpassword999"), Kind::Secret);
        assert_eq!(classify("-----BEGIN RSA PRIVATE KEY-----"), Kind::Secret);
    }

    #[test]
    fn classifies_json() {
        assert_eq!(classify("{\"name\":\"clip\",\"age\":30}"), Kind::Json);
        assert_eq!(classify("[1, 2, 3]"), Kind::Json);
        assert_eq!(classify("{\"a\":\"}\"}"), Kind::Json);
        // race floue mais cohérente pour ce format
        assert_eq!(classify("{not json at all"), Kind::Text);
    }

    #[test]
    fn classifies_shell() {
        assert_eq!(classify("$ cd /tmp && ls -la"), Kind::Shell);
        assert_eq!(classify("git status && git push"), Kind::Shell);
        assert_eq!(classify("cargo test"), Kind::Shell);
    }

    #[test]
    fn classifies_path() {
        assert_eq!(classify("/home/user/file.txt"), Kind::Path);
        assert_eq!(classify("~/docs/notes.md"), Kind::Path);
        assert_eq!(classify("./src/main.rs"), Kind::Path);
        assert_eq!(classify("C:\\Users\\test\\a.json"), Kind::Path);
    }

    #[test]
    fn classifies_code() {
        assert_eq!(
            classify("fn main() { println!(\"hi\"); }"),
            Kind::Code
        );
    }

    #[test]
    fn classifies_color_hex() {
        assert_eq!(classify("#fff"), Kind::Color);
        assert_eq!(classify("#ffffff"), Kind::Color);
        assert_eq!(classify("#ff0000"), Kind::Color);
        assert_eq!(classify("#1f64b0"), Kind::Color);
        assert_eq!(classify("#12345678"), Kind::Color);
        assert_eq!(classify("#abcd"), Kind::Color);
        // invalide : chiffres non hex
        assert_ne!(classify("#ggg123"), Kind::Color);
        // longueur 5 non hex
        assert_ne!(classify("#abcde"), Kind::Color);
    }

    #[test]
    fn classifies_color_functions() {
        assert_eq!(classify("rgb(255, 0, 0)"), Kind::Color);
        assert_eq!(classify("rgba(0%, 50%, 25%, 0.5)"), Kind::Color);
        assert_eq!(classify("hsl(120, 50%, 50%)"), Kind::Color);
        assert_eq!(classify("hsla(0, 100%, 50%, 0.8)"), Kind::Color);
        assert_eq!(classify("hwb(120 50 50)"), Kind::Color);
        assert_eq!(classify("oklch(0.7 0.1 180)"), Kind::Color);
        assert_eq!(classify("lab(50% 20 30)"), Kind::Color);
        // parenthèses non équilibrées / contenu non colorimé
        assert_ne!(classify("rgb(1 2"), Kind::Color);
        assert_ne!(classify("hello world"), Kind::Color);
    }

    #[test]
    fn classifies_text() {
        assert_eq!(classify("Hello world this is a short text"), Kind::Text);
    }
}
