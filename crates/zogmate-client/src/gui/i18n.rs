//! Langue de l'interface. Le français est la langue d'écriture du code :
//! chaque texte affiché passe par [`tr`] (ou [`tf!`] quand il contient des
//! valeurs), qui renvoie sa traduction quand l'application est en anglais.
//! La langue suit celle du système, sauf choix contraire dans les réglages.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

#[path = "i18n_en.rs"]
pub mod en;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Fr,
    En,
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn lang() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Lang::En,
        _ => Lang::Fr,
    }
}

/// Applique le réglage : `"fr"`, `"en"`, ou autre chose (langue du système).
pub fn set(setting: &str) {
    let lang = match setting {
        "fr" => Lang::Fr,
        "en" => Lang::En,
        _ => system(),
    };
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

/// Langue du système : français si Windows (ou la session) est en français,
/// anglais dans tous les autres cas.
pub fn system() -> Lang {
    if system_locale().to_ascii_lowercase().starts_with("fr") {
        Lang::Fr
    } else {
        Lang::En
    }
}

#[cfg(windows)]
fn system_locale() -> String {
    use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
    let mut buf = [0u16; 85];
    let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
}

#[cfg(not(windows))]
fn system_locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|v| !v.is_empty())
        .unwrap_or_default()
}

fn table() -> &'static HashMap<&'static str, &'static str> {
    static TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    TABLE.get_or_init(|| en::EN.iter().copied().collect())
}

/// Ce texte a-t-il son anglais ?
#[cfg(test)]
pub fn en_for_tests(text: &str) -> bool {
    table().contains_key(text)
}

/// L'anglais de ce texte, quelle que soit la langue de l'interface.
#[cfg(test)]
pub fn english_for_tests(text: &str) -> &str {
    table().get(text).copied().unwrap_or(text)
}

/// Texte dans la langue de l'interface.
pub fn tr(text: &'static str) -> &'static str {
    match lang() {
        Lang::Fr => text,
        Lang::En => table().get(text).copied().unwrap_or(text),
    }
}

/// Remplit un gabarit : `{}` prend la valeur suivante, `{0}`, `{1}`… une
/// valeur précise (quand l'ordre des mots change d'une langue à l'autre).
pub fn fill(template: &'static str, args: &[&dyn Display]) -> String {
    fill_with(tr(template), |i| args.get(i).map(|a| a.to_string()))
}

fn fill_with(template: &str, arg: impl Fn(usize) -> Option<String>) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut next = 0;
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                out.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                out.push('}');
            }
            '{' => {
                let mut index = String::new();
                for d in chars.by_ref() {
                    if d == '}' {
                        break;
                    }
                    index.push(d);
                }
                let i = index.parse().unwrap_or_else(|_| {
                    next += 1;
                    next - 1
                });
                out.push_str(&arg(i).unwrap_or_default());
            }
            c => out.push(c),
        }
    }
    out
}

/// Comme `format!`, mais le gabarit est traduit. Les valeurs sont
/// positionnelles : `tf!("{} a rejoint le canal", nom)`.
macro_rules! tf {
    ($template:literal $(, $arg:expr)* $(,)?) => {
        $crate::i18n::fill($template, &[$(&$arg as &dyn std::fmt::Display),*])
    };
}

/// Traduit un message venu d'ailleurs (serveur, réseau, système), écrit en
/// français : texte exact, ou gabarit dont les parties variables sont
/// conservées. Un message inconnu reste tel quel.
pub fn td(text: &str) -> String {
    if lang() == Lang::Fr || text.is_empty() {
        return text.to_string();
    }
    translate_dynamic(text, 0)
}

fn translate_dynamic(text: &str, depth: usize) -> String {
    if let Some(en) = table().get(text) {
        return en.to_string();
    }
    if depth > 3 {
        return text.to_string();
    }
    for (fr, en) in en::EN_DYN {
        if let Some(parts) = capture(fr, text) {
            // Une partie variable peut elle-même être un message connu
            // (« Partage arrêté : connexion perdue »).
            let parts: Vec<String> = parts
                .iter()
                .map(|p| translate_dynamic(p, depth + 1))
                .collect();
            return fill_with(en, |i| parts.get(i).cloned());
        }
    }
    // Chaîne d'erreurs « contexte : cause » (ou « context: cause » quand le
    // début est déjà traduit) : on traduit chaque maillon.
    for separator in [" : ", ": "] {
        if let Some((head, tail)) = text.split_once(separator) {
            let (h, t) = (
                translate_dynamic(head, depth + 1),
                translate_dynamic(tail, depth + 1),
            );
            if h != head || t != tail {
                return format!("{h}: {t}");
            }
        }
    }
    // Message du serveur déjà mis en majuscule par l'interface.
    let mut chars = text.chars();
    if let Some(first) = chars.next().filter(|c| c.is_uppercase()) {
        let lower: String = first.to_lowercase().chain(chars).collect();
        let translated = translate_dynamic(&lower, 4);
        if translated != lower {
            let mut c = translated.chars();
            return match c.next() {
                Some(f) => f.to_uppercase().chain(c).collect(),
                None => translated,
            };
        }
    }
    text.to_string()
}

/// Fait correspondre `text` au gabarit `pattern` (parties variables `{}`).
fn capture<'a>(pattern: &str, text: &'a str) -> Option<Vec<&'a str>> {
    let mut pieces = pattern.split("{}");
    let first = pieces.next()?;
    let mut rest = text.strip_prefix(first)?;
    let mut out = Vec::new();
    let pieces: Vec<&str> = pieces.collect();
    if pieces.is_empty() {
        return rest.is_empty().then_some(out);
    }
    for (i, piece) in pieces.iter().enumerate() {
        let last = i == pieces.len() - 1;
        if piece.is_empty() {
            // `{}` en fin de gabarit : tout le reste.
            if !last {
                return None;
            }
            out.push(rest);
            rest = "";
        } else if last {
            let value = rest.strip_suffix(piece)?;
            out.push(value);
            rest = "";
        } else {
            let at = rest.find(piece)?;
            out.push(&rest[..at]);
            rest = &rest[at + piece.len()..];
        }
    }
    rest.is_empty().then_some(out)
}

/// Cause d'erreur (texte venu du réseau ou d'une bibliothèque) dans la
/// langue de l'interface, pour l'insérer dans une phrase.
pub fn te(cause: impl std::fmt::Display) -> String {
    td(&cause.to_string())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn templates() {
        assert_eq!(fill_with("{} et {}", |i| Some(i.to_string())), "0 et 1");
        assert_eq!(
            fill_with("{1} puis {0} {{x}}", |i| Some(i.to_string())),
            "1 puis 0 {x}"
        );
        assert_eq!(fill_with("{} seul", |_| None), " seul");
        assert_eq!(
            capture("{} a rejoint {}", "Léa a rejoint Jeux"),
            Some(vec!["Léa", "Jeux"])
        );
        assert_eq!(
            capture("canal « {} » créé", "canal « Jeux » créé"),
            Some(vec!["Jeux"])
        );
        assert_eq!(capture("exact", "exact"), Some(vec![]));
        assert_eq!(capture("exact", "exact non"), None);
        assert_eq!(capture("{} est parti", "rien à voir"), None);
    }

    /// Chaque traduction garde les valeurs de l'original, et rien n'est
    /// traduit deux fois différemment.
    #[test]
    fn table_is_consistent() {
        let holes = |s: &str| s.matches('{').count() - 2 * s.matches("{{").count();
        let mut seen = HashMap::new();
        for (fr, en) in en::EN.iter().chain(en::EN_DYN) {
            assert!(holes(en) <= holes(fr), "trop de valeurs : {fr:?} -> {en:?}");
            assert!(!en.is_empty(), "traduction vide : {fr:?}");
            if let Some(other) = seen.insert(*fr, *en) {
                assert_eq!(other, *en, "deux traductions pour {fr:?}");
            }
        }
    }

    /// Texte écrit à cet endroit du code, guillemets compris au départ.
    pub fn literal(code: &str) -> Option<String> {
        let mut chars = code.trim_start().strip_prefix('"')?.chars();
        let mut out = String::new();
        loop {
            match chars.next()? {
                '"' => return Some(out),
                '\\' => match chars.next()? {
                    'n' => out.push('\n'),
                    '\n' => chars = chars.as_str().trim_start().chars(),
                    // `\u{…}` : trop rare pour être suivi ici.
                    'u' => return None,
                    c => out.push(c),
                },
                c => out.push(c),
            }
        }
    }

    /// Tout ce que l'interface écrit par `tr` et `tf!` est dans la première
    /// table : la seconde ne sert qu'aux messages venus d'ailleurs.
    #[test]
    fn the_interface_is_fully_translated() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut missing = Vec::new();
        for dir in [src.clone(), src.join("gui")] {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.extension().is_none_or(|e| e != "rs") || path.ends_with("gui/i18n.rs") {
                    continue;
                }
                let code = std::fs::read_to_string(&path)
                    .unwrap()
                    .replace("\r\n", "\n");
                for call in ["tr(", "tf!("] {
                    for (at, _) in code.match_indices(call) {
                        let before = code[..at].chars().next_back();
                        if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                            continue;
                        }
                        if let Some(text) = literal(&code[at + call.len()..])
                            && !table().contains_key(text.as_str())
                        {
                            missing.push(text);
                        }
                    }
                }
            }
        }
        assert!(missing.is_empty(), "sans anglais : {missing:#?}");
    }

    #[test]
    fn dynamic_messages() {
        CURRENT.store(Lang::En as u8, Ordering::Relaxed);
        // Inconnu : inchangé.
        assert_eq!(td("message jamais vu"), "message jamais vu");
        assert_eq!(td("canal plein"), "channel full");
        assert_eq!(td("Canal plein"), "Channel full");
        assert_eq!(td("expulsé par Léa : spam"), "kicked by Léa: spam");
        assert_eq!(
            td("connexion refusée : mot de passe incorrect"),
            "connection refused: wrong password"
        );
        // Début déjà en anglais, cause encore en français.
        assert_eq!(
            td("Disconnected: le serveur a fermé la connexion"),
            "Disconnected: the server closed the connection"
        );
        assert_eq!(tr("Annuler"), "Cancel");
        assert_eq!(
            tf!("{} a rejoint le canal", "Léa"),
            "Léa joined the channel"
        );
        CURRENT.store(Lang::Fr as u8, Ordering::Relaxed);
        assert_eq!(td("Annuler"), "Annuler");
    }
}
