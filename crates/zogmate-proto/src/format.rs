//! Mise en forme légère des messages : le texte voyage tel quel, et chaque
//! application le met en forme à l'affichage.
//!
//! `**gras**`, `*italique*` ou `_italique_`, `__souligné__`, `~~barré~~`,
//! `` `code` ``, un bloc de code entre deux lignes « ``` » (suivies, si on veut,
//! du nom du langage), « > » en début de ligne pour une citation,
//! `[c=red]texte[/c]` pour une couleur et `[bg=red]texte[/bg]` pour un fond.

use crate::syntax::{self, Token};

use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    Text,
    Quote,
    Code,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
    /// Couleur du texte et du fond : rang dans [`INKS`].
    pub ink: Option<u8>,
    pub back: Option<u8>,
    /// Dans un bloc de code : ce que c'est pour le langage.
    pub token: Option<Token>,
}

/// Couleurs possibles. Chaque application choisit leur teinte selon son thème.
pub const INKS: [&str; 8] = [
    "red", "orange", "yellow", "green", "blue", "purple", "pink", "gray",
];

/// Morceau de message, débarrassé de ses marques.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub kind: BlockKind,
    pub text: String,
    /// Langage d'un bloc de code, tel qu'écrit ; vide s'il n'est pas dit.
    pub lang: String,
    /// Octets de `text` qui ne sont pas en style ordinaire, dans l'ordre.
    pub styles: Vec<(Range<usize>, Style)>,
}

/// Commandes de mise en forme : noms (français, anglais) et ce qui entoure le
/// texte. Une citation se met devant chaque ligne.
pub const COMMANDS: [(&str, &str, &str, &str); 6] = [
    ("quote", "citation", "> ", ""),
    ("code", "code", "```\n", "\n```"),
    ("gras", "bold", "**", "**"),
    ("italique", "italic", "*", "*"),
    ("souligne", "underline", "__", "__"),
    ("barre", "strike", "~~", "~~"),
];

/// Remplace « /quote texte », « /code texte »… par le texte mis en forme.
pub fn expand_command(text: &str) -> String {
    let command = text.strip_prefix('/').and_then(|rest| {
        let (name, body) = rest.split_once(char::is_whitespace)?;
        let name = name.to_lowercase();
        let found = COMMANDS.iter().find(|c| c.0 == name || c.1 == name)?;
        let body = body.trim();
        (!body.is_empty()).then_some((found, body))
    });
    match command {
        Some(((_, _, before, ""), body)) => {
            let lines: Vec<String> = body.lines().map(|l| format!("{before}{l}")).collect();
            lines.join("\n")
        }
        Some(((_, _, before, after), body)) => format!("{before}{body}{after}"),
        None => text.to_string(),
    }
}

/// Le texte seul, sans ses marques : aperçus, messages épinglés.
pub fn plain_text(text: &str) -> String {
    let blocks: Vec<String> = format_text(text).into_iter().map(|b| b.text).collect();
    blocks.join("\n")
}

/// Découpe un message en blocs mis en forme.
pub fn format_text(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("```") {
        let Some((code, next)) = after.split_once("```") else {
            break;
        };
        if code.trim().is_empty() {
            break;
        }
        lines(before, &mut out);
        let (lang, code) = split_lang(code);
        let text = code.trim_end().to_string();
        // Le nom écrit après les accents graves passe avant ce qu'on devine.
        let lang = if lang.is_empty() {
            syntax::detect(&text)
        } else {
            lang
        };
        let styles = syntax::highlight(lang, &text)
            .into_iter()
            .map(|(range, token)| {
                let token = Some(token);
                (
                    range,
                    Style {
                        token,
                        ..Style::default()
                    },
                )
            })
            .collect();
        out.push(Block {
            kind: BlockKind::Code,
            text,
            lang: lang.to_string(),
            styles,
        });
        rest = next;
    }
    lines(rest, &mut out);
    out
}

/// « ```rust » : le nom du langage n'est pas du code.
fn split_lang(code: &str) -> (&str, &str) {
    let name = |c: char| c.is_alphanumeric() || "+#-".contains(c);
    match code.split_once('\n') {
        Some((lang, body)) if !body.trim().is_empty() && lang.trim().chars().all(name) => {
            (lang.trim(), body)
        }
        _ => ("", code),
    }
}

/// Un texte en cours d'écriture : ses morceaux stylés, et ses marques (`None`),
/// à leur place dans le texte brut.
pub fn sketch(text: &str) -> Vec<(Range<usize>, Option<Style>)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(open) = text[at..].find("```").map(|i| at + i) {
        let Some(end) = text[open + 3..].find("```").map(|i| open + 6 + i) else {
            break;
        };
        sketch_part(text, at..open, &mut out);
        let code = Style {
            code: true,
            ..Style::default()
        };
        out.extend([
            (open..open + 3, None),
            (open + 3..end - 3, Some(code)),
            (end - 3..end, None),
        ]);
        at = end;
    }
    sketch_part(text, at..text.len(), &mut out);
    out.retain(|(r, _)| !r.is_empty());
    out
}

fn sketch_part(text: &str, bytes: Range<usize>, out: &mut Vec<(Range<usize>, Option<Style>)>) {
    let (_, source) = inline_from(BlockKind::Text, &text[bytes.clone()]);
    let mut from = bytes.start;
    for (r, style) in source {
        let r = bytes.start + r.start..bytes.start + r.end;
        out.push((from..r.start, None));
        from = r.end;
        if style != Style::default() {
            out.push((r, Some(style)));
        }
    }
    out.push((from..bytes.end, None));
}

/// Sépare les citations du texte ordinaire.
fn lines(text: &str, out: &mut Vec<Block>) {
    let mut push = |quoted: bool, part: &str| {
        let part = part.trim_matches('\n');
        if part.trim().is_empty() {
            return;
        }
        let kind = [BlockKind::Text, BlockKind::Quote][usize::from(quoted)];
        out.push(inline(kind, part));
    };
    let mut part = String::new();
    let mut quoted = false;
    for line in text.split('\n') {
        let quote = line.strip_prefix("> ");
        if quote.is_some() != quoted {
            push(quoted, &std::mem::take(&mut part));
            quoted = quote.is_some();
        }
        part.push_str(quote.unwrap_or(line));
        part.push('\n');
    }
    push(quoted, &part);
}

const MARKS: [&str; 5] = ["**", "__", "~~", "*", "_"];

/// Couleur du texte, ou du fond : début et fin.
const PAINTS: [(&str, &str); 2] = [("[c=", "[/c]"), ("[bg=", "[/bg]")];

/// « [c=red] » au début de `rest` : sa sorte, la couleur et sa longueur.
fn paint(rest: &str) -> Option<(usize, u8, usize)> {
    if !rest.starts_with('[') {
        return None;
    }
    PAINTS.iter().enumerate().find_map(|(kind, (open, _))| {
        let (name, _) = rest.strip_prefix(open)?.split_once(']')?;
        let ink = INKS.iter().position(|i| *i == name)?;
        Some((kind, ink as u8, open.len() + name.len() + 1))
    })
}

struct Inline<'a> {
    text: &'a str,
    /// Code et adresses web : rien n'y est mis en forme.
    kept: Vec<(Range<usize>, bool)>,
    out: Block,
    /// D'où vient chaque morceau, dans le texte brut.
    source: Vec<(Range<usize>, Style)>,
}

fn inline(kind: BlockKind, text: &str) -> Block {
    inline_from(kind, text).0
}

fn inline_from(kind: BlockKind, text: &str) -> (Block, Vec<(Range<usize>, Style)>) {
    let mut kept: Vec<(Range<usize>, bool)> = Vec::new();
    let mut at = 0;
    while let Some(open) = text[at..].find('`').map(|i| at + i) {
        let Some(len) = text[open + 1..].find('`') else {
            break;
        };
        let end = open + len + 2;
        if text[open + 1..end - 1].trim().is_empty() {
            at = open + 1;
        } else {
            kept.push((open..end, true));
            at = end;
        }
    }
    for (mut link, _) in crate::find_web_links(text) {
        // La fin d'une couleur collée à une adresse n'en fait pas partie.
        for (_, close) in PAINTS {
            if let Some(i) = text[link.clone()].find(close.trim_end_matches(']')) {
                link.end = link.start + i;
            }
        }
        if !kept
            .iter()
            .any(|(k, _)| k.start < link.end && link.start < k.end)
        {
            kept.push((link, false));
        }
    }
    kept.sort_by_key(|(k, _)| k.start);
    let mut run = Inline {
        text,
        kept,
        out: Block {
            kind,
            text: String::with_capacity(text.len()),
            lang: String::new(),
            styles: Vec::new(),
        },
        source: Vec::new(),
    };
    run.walk(0..text.len(), Style::default());
    (run.out, run.source)
}

impl Inline<'_> {
    fn push(&mut self, bytes: Range<usize>, style: Style) {
        if !bytes.is_empty() {
            self.source.push((bytes.clone(), style));
        }
        let start = self.out.text.len();
        self.out.text.push_str(&self.text[bytes]);
        let end = self.out.text.len();
        if style == Style::default() || start == end {
            return;
        }
        match self.out.styles.last_mut() {
            Some((range, last)) if *last == style && range.end == start => range.end = end,
            _ => self.out.styles.push((start..end, style)),
        }
    }

    fn kept_at(&self, at: usize) -> Option<(Range<usize>, bool)> {
        let i = self.kept.partition_point(|(k, _)| k.end <= at);
        let (range, code) = self.kept.get(i)?;
        (range.start <= at).then(|| (range.clone(), *code))
    }

    fn walk(&mut self, bytes: Range<usize>, style: Style) {
        let (mut at, mut from) = (bytes.start, bytes.start);
        // Marques sans fin possible d'ici au bout : inutile de la rechercher.
        let mut dead = [false; MARKS.len()];
        let mut unpainted = [false; PAINTS.len()];
        while at < bytes.end {
            if let Some((range, code)) = self.kept_at(at) {
                if code {
                    self.push(from..at, style);
                    let code = Style {
                        code: true,
                        ..style
                    };
                    self.push(range.start + 1..range.end - 1, code);
                    from = range.end;
                }
                at = range.end;
                continue;
            }
            let rest = &self.text[at..bytes.end];
            if let Some((kind, ink, len)) = paint(rest) {
                let mut inner = style;
                let slot = [&mut inner.ink, &mut inner.back][kind].replace(ink);
                let end = PAINTS[kind].1;
                let close = if slot.is_none() && !unpainted[kind] {
                    self.find(at + len, bytes.end, end)
                } else {
                    None
                };
                if let Some(close) = close {
                    self.push(from..at, style);
                    self.walk(at + len..close, inner);
                    from = close + end.len();
                    at = from;
                } else {
                    unpainted[kind] |= slot.is_none();
                    at += len;
                }
                continue;
            }
            let Some(i) = MARKS.iter().position(|m| rest.starts_with(m)) else {
                at += rest.chars().next().map_or(1, char::len_utf8);
                continue;
            };
            let (mark, inner) = (MARKS[i], with(style, i));
            let len = mark.len();
            let close = match inner {
                Some(_) if !dead[i] && self.opens(at, mark) => {
                    let close = self.close(at + len, bytes.end, mark);
                    dead[i] = close.is_none();
                    close
                }
                _ => None,
            };
            if let (Some(close), Some(inner)) = (close, inner) {
                self.push(from..at, style);
                self.walk(at + len..close, inner);
                from = close + len;
                at = from;
            } else {
                at += len;
            }
        }
        self.push(from..bytes.end, style);
    }

    fn opens(&self, at: usize, mark: &str) -> bool {
        let before = self.text[..at].chars().next_back();
        let after = self.text[at + mark.len()..].chars().next();
        let free = match mark {
            "*" => before.is_none_or(|c| !c.is_alphanumeric()),
            // Ni dans « un_nom_de_fichier », ni dans « ¯\_(ツ)_/¯ ».
            "_" | "__" => before.is_none_or(|c| c.is_whitespace() || "([{\"'«*~_".contains(c)),
            _ => true,
        };
        free && after.is_some_and(|c| !c.is_whitespace())
    }

    /// Où est `end`, hors du code et des adresses.
    fn find(&self, from: usize, to: usize, end: &str) -> Option<usize> {
        let mut at = from;
        while let Some(found) = self.text[at..to].find(end).map(|i| at + i) {
            match self.kept_at(found) {
                Some((range, _)) => at = range.end.min(to),
                None => return Some(found),
            }
        }
        None
    }

    /// Où se referme `mark`, à partir de `from`.
    fn close(&self, from: usize, end: usize, mark: &str) -> Option<usize> {
        let sign = mark.as_bytes()[0];
        let bytes = self.text.as_bytes();
        let mut at = from;
        while at < end {
            if let Some((range, _)) = self.kept_at(at) {
                at = range.end;
                continue;
            }
            if bytes[at] != sign {
                at += 1;
                continue;
            }
            let run = bytes[at..end].iter().take_while(|b| **b == sign).count();
            // « ***gras et italique*** » : la première marque ouverte ferme en
            // dernier.
            let place = at + run.saturating_sub(mark.len());
            let fits = match mark.len() {
                1 => run == 1 || run == 3,
                _ => run >= 2,
            };
            let before = self.text[..at].chars().next_back();
            let after = self.text[at + run..].chars().next();
            let word = after.is_some_and(char::is_alphanumeric) && matches!(mark, "*" | "_" | "__");
            if fits && place > from && !word && before.is_some_and(|c| !c.is_whitespace()) {
                return Some(place);
            }
            at += run;
        }
        None
    }
}

/// `style` avec la marque `i` en plus, ou rien si elle est déjà ouverte.
fn with(mut style: Style, i: usize) -> Option<Style> {
    let flag = match MARKS[i] {
        "**" => &mut style.bold,
        "__" => &mut style.underline,
        "~~" => &mut style.strike,
        _ => &mut style.italic,
    };
    (!std::mem::replace(flag, true)).then_some(style)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Écrit les blocs d'une façon facile à comparer.
    fn show(text: &str) -> String {
        let mut out = Vec::new();
        for b in format_text(text) {
            let mut s = match b.kind {
                BlockKind::Text => String::new(),
                BlockKind::Quote => "Q:".to_string(),
                BlockKind::Code => "C:".to_string(),
            };
            let mut at = 0;
            for (r, style) in &b.styles {
                s += &b.text[at..r.start];
                let flags = [
                    (style.bold, 'g'),
                    (style.italic, 'i'),
                    (style.underline, 'u'),
                    (style.strike, 's'),
                    (style.code, 'c'),
                ];
                let mut flags: String = flags.iter().filter(|f| f.0).map(|f| f.1).collect();
                for (ink, sign) in [(style.ink, '#'), (style.back, '@')] {
                    if let Some(i) = ink {
                        flags += &format!("{sign}{}", INKS[i as usize]);
                    }
                }
                s += &format!("<{flags}:{}>", &b.text[r.clone()]);
                at = r.end;
            }
            s += &b.text[at..];
            out.push(s);
        }
        out.join("|")
    }

    #[test]
    fn styles() {
        for (text, wanted) in [
            ("un **mot** gras", "un <g:mot> gras"),
            (
                "*a* et _b_ et __c__ et ~~d~~",
                "<i:a> et <i:b> et <u:c> et <s:d>",
            ),
            ("***tout***", "<gi:tout>"),
            ("**a *b* c**", "<g:a ><gi:b><g: c>"),
            ("*a **b** c*", "<i:a ><gi:b><i: c>"),
            ("`x*y*` et **`z`**", "<c:x*y*> et <gc:z>"),
            ("é**è**à", "é<g:è>à"),
            ("[c=red]`[/c]` non", "[c=red]<c:[/c]> non"),
            ("[c=red]a **b**[/c] c", "<#red:a ><g#red:b> c"),
            ("[bg=blue][c=gray]a[/c][/bg]", "<#gray@blue:a>"),
            ("**[c=red]a[/c]**", "<g#red:a>"),
            ("[c=red]https://a.fr/b[/c]", "<#red:https://a.fr/b>"),
        ] {
            assert_eq!(show(text), wanted, "{text}");
        }
    }

    #[test]
    fn ordinary_text_is_left_alone() {
        for text in [
            "2 * 3 * 4 = 24",
            "2*3*4",
            "un_nom_de_fichier",
            "¯\\_(ツ)_/¯",
            "** ** et __ et ~~",
            "**pas fini",
            "`seul",
            "https://a.fr/un_deux_*trois*",
            ">.< et a > b",
            "``` ```",
            "[c=red]pas fini",
            "[c=beige]inconnue[/c]",
            "tab[c=3] et [/c]",
        ] {
            assert_eq!(show(text), text, "{text}");
        }
    }

    fn token(token: Token) -> Style {
        Style {
            token: Some(token),
            ..Style::default()
        }
    }

    /// Chaque octet garde sa place : seules les marques et les styles sont dits.
    #[test]
    fn a_sketch_keeps_every_mark_in_place() {
        let text = "a **b** [c=red]é[/c]\n```\nx\n```";
        let seen: Vec<(&str, bool)> = sketch(text)
            .into_iter()
            .map(|(r, style)| (&text[r], style.is_some()))
            .collect();
        let wanted = [
            ("**", false),
            ("b", true),
            ("**", false),
            ("[c=red]", false),
            ("é", true),
            ("[/c]", false),
            ("```", false),
            ("\nx\n", true),
            ("```", false),
        ];
        assert_eq!(seen, wanted);
    }

    #[test]
    fn blocks() {
        assert_eq!(
            show("avant\n> cité\n> **deux**\naprès"),
            "avant|Q:cité\n<g:deux>|après"
        );
        assert_eq!(
            show("vois ```rust\nlet *x*;\n```\nok"),
            "vois |C:<:let> *x*;|ok"
        );
        assert_eq!(show("```a```"), "C:a");
        let code = format_text("```c++\nint a;\n```").remove(0);
        assert_eq!((code.lang.as_str(), code.text.as_str()), ("c++", "int a;"));
        assert_eq!(code.styles[0], (0..3, token(Token::Type)));
        assert_eq!(plain_text("> **a**\nb"), "a\nb");
    }

    #[test]
    fn commands() {
        assert_eq!(expand_command("/quote a\nb"), "> a\n> b");
        assert_eq!(expand_command("/code a"), "```\na\n```");
        assert_eq!(expand_command("/BOLD a b"), "**a b**");
        assert_eq!(expand_command("/quote"), "/quote");
        assert_eq!(expand_command("/home/moi va"), "/home/moi va");
    }

    #[test]
    fn a_text_full_of_marks_is_quick() {
        let start = std::time::Instant::now();
        for seed in [
            "*a ",
            "**a _b ",
            "_*",
            "`*",
            "> *",
            "***a",
            "~~a**b__c ",
            "[c=red]a",
            "[bg=red][c=red]",
        ] {
            format_text(&seed.repeat(1500));
        }
        assert!(start.elapsed().as_millis() < 500);
    }
}
