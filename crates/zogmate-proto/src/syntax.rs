//! Coloration des blocs de code : une lecture légère, la même pour tous les
//! langages, qui reconnaît commentaires, textes, nombres, mots réservés, types
//! et fonctions. Le client web (`highlight` dans `app.js`) suit les mêmes règles.

use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token {
    Keyword,
    Text,
    Comment,
    Number,
    Function,
    Type,
    /// Balise HTML, clé de JSON, ligne retirée d'un « diff ».
    Name,
}

/// Ce qui distingue une famille de langages.
struct Family {
    names: &'static str,
    /// Début d'un commentaire qui va jusqu'au bout de la ligne.
    line: &'static [&'static str],
    /// Début et fin d'un commentaire de plusieurs lignes.
    block: &'static [(&'static str, &'static str)],
    words: &'static str,
}

const FAMILIES: [Family; 5] = [
    Family {
        names: "rust rs javascript js jsx typescript ts tsx java kotlin kt c h cpp c++ cc hpp cs c# csharp go golang swift dart scala php json css scss",
        line: &["//"],
        block: &[("/*", "*/")],
        words: "abstract as async await base break case catch class const constexpr continue crate debugger default defer def delete do dyn echo else enum explicit export extends extern false final finally fn for foreach friend from fun func function global go goto if impl implements import in inline instanceof interface internal is let loop match mod module move mut mutable namespace new nil null nullptr operator out override package private protected pub public range readonly record ref return sealed select self sizeof static struct super switch template this throw throws trait true try type typedef typename typeof undefined union unsafe use using val var virtual volatile when where while with yield",
    },
    Family {
        names: "python py ruby rb elixir ex r julia jl",
        line: &["#"],
        block: &[("\"\"\"", "\"\"\""), ("'''", "'''")],
        words: "and as assert async await begin break case class continue def del do elif else elsif end ensure except False finally for from function global if import in is lambda let match module new next nil None nonlocal not or pass raise redo rescue retry return self super then True true false try undef unless until using when while with yield",
    },
    Family {
        names: "bash sh shell zsh console powershell ps1 dockerfile docker makefile make yaml yml toml ini conf nginx",
        line: &["#"],
        block: &[],
        words: "case do done elif else esac export fi for function if in local param return select set source then trap unset until while true false null yes no on off FROM RUN CMD COPY ADD ENV ARG WORKDIR EXPOSE ENTRYPOINT USER VOLUME sudo echo cd",
    },
    Family {
        names: "sql mysql postgres postgresql sqlite lua haskell hs",
        line: &["--"],
        block: &[("/*", "*/")],
        words: "add all alter and as asc begin between by case column commit constraint create cross database default delete desc distinct do drop else elseif end exists false for foreign from full function group having if in index inner insert into is join key left like limit local module nil not null offset on or order outer primary references repeat return right rollback select set table then true union unique until update values view when where while with",
    },
    Family {
        names: "html xml svg vue svelte",
        line: &[],
        block: &[("<!--", "-->")],
        words: "",
    },
];

/// Types courants qui s'écrivent en minuscules.
const TYPES: &str = "any bigint bool boolean byte char decimal double f32 f64 float i128 i16 i32 i64 i8 int integer isize long number object short signed sint str string timestamp u128 u16 u32 u64 u8 uint unsigned usize varchar void";

fn has(list: &str, word: &str) -> bool {
    list.split(' ').any(|w| w == word)
}

/// Sans langage annoncé, un bloc est-il du code, ou un simple texte ?
fn looks_like_code(text: &str) -> bool {
    text.contains("=>")
        || text.contains("();")
        || text.lines().any(|l| {
            let l = l.trim_end();
            l.ends_with([';', '{']) || (l.ends_with(':') && l.contains('('))
        })
}

/// Morceaux colorés de `code`, dans l'ordre.
pub fn highlight(lang: &str, code: &str) -> Vec<(Range<usize>, Token)> {
    let lang = lang.to_lowercase();
    if lang == "diff" || lang == "patch" {
        return diff(code);
    }
    let family = match FAMILIES.iter().find(|f| has(f.names, &lang)) {
        Some(f) => f,
        None if lang.is_empty() && looks_like_code(code) => &FAMILIES[0],
        None => return Vec::new(),
    };
    let markup = family.words.is_empty();
    let sql = std::ptr::eq(family, &FAMILIES[3]);
    let mut out: Vec<(Range<usize>, Token)> = Vec::new();
    let mut at = 0;
    // Dans une balise HTML, entre « < » et « > ».
    let mut tag = false;
    // Le mot d'avant annonçait le nom d'une fonction.
    let mut naming = false;
    // Plus aucun accent grave ne se referme d'ici au bout.
    let mut alone = false;
    while let Some(c) = code[at..].chars().next() {
        let rest = &code[at..];
        let start = at;
        let before = code[..at].chars().next_back();
        if let Some((open, close)) = family.block.iter().find(|(o, _)| rest.starts_with(o)) {
            let end = rest[open.len()..].find(close);
            at += end.map_or(rest.len(), |i| open.len() + i + close.len());
            out.push((start..at, Token::Comment));
        } else if family.line.iter().any(|l| rest.starts_with(l))
            // « http:// » et « $# » ne commencent pas un commentaire.
            && before.is_none_or(|b| b != ':' && b != '$')
            && (c != '#' || before.is_none_or(|b| b.is_whitespace() || b == ';'))
        {
            at += rest.find('\n').unwrap_or(rest.len());
            out.push((start..at, Token::Comment));
        } else if matches!(c, '"' | '\'' | '`') && (tag || !markup) && !(alone && c == '`') {
            let Some(len) = quoted(rest, c, &lang) else {
                alone |= c == '`';
                at += 1;
                continue;
            };
            at += len;
            let key = c == '"' && code[at..].trim_start().starts_with(':');
            let token = if key && lang == "json" {
                Token::Name
            } else {
                Token::Text
            };
            out.push((start..at, token));
        } else if markup && c == '<' {
            tag = true;
            at += 1;
            let word = |c: char| c.is_alphanumeric() || "/!?-:".contains(c);
            at += code[at..].find(|c| !word(c)).unwrap_or(code.len() - at);
            out.push((start..at, Token::Name));
        } else if markup {
            if c == '>' && tag {
                tag = false;
                out.push((start..start + 1, Token::Name));
            }
            at += c.len_utf8();
            if tag && c.is_alphabetic() {
                let word = |c: char| c.is_alphanumeric() || "-:_@.".contains(c);
                at += code[at..].find(|c| !word(c)).unwrap_or(code.len() - at);
                out.push((start..at, Token::Type));
            }
        } else if c.is_ascii_digit() {
            let word = |c: char| c.is_ascii_alphanumeric() || c == '.' || c == '_';
            at += rest.find(|c| !word(c)).unwrap_or(rest.len());
            // « 0..10 » : deux nombres.
            if let Some(i) = code[start..at].find("..") {
                at = start + i;
            }
            out.push((start..at, Token::Number));
        } else if c.is_alphabetic() || c == '_' {
            let word = |c: char| c.is_alphanumeric() || c == '_';
            at += rest.find(|c| !word(c)).unwrap_or(rest.len());
            let word = &code[start..at];
            let small = word.to_lowercase();
            let after = code[at..].chars().next();
            let capital = c.is_uppercase() && word.chars().any(char::is_lowercase);
            let member = before == Some('.');
            let named = std::mem::replace(&mut naming, has("fn fun func function def", word));
            let token = if !member && has(family.words, if sql { &small } else { word }) {
                Token::Keyword
            } else if !member && has(TYPES, if sql { &small } else { word }) {
                Token::Type
            } else if named || after == Some('(') || (after == Some('!') && lang != "c") {
                Token::Function
            } else if capital {
                Token::Type
            } else {
                continue;
            };
            out.push((start..at, token));
        } else {
            at += c.len_utf8();
        }
    }
    out
}

/// Longueur du texte entre guillemets au début de `rest`, s'il se referme.
fn quoted(rest: &str, quote: char, lang: &str) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in rest.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            // Seul l'accent grave va d'une ligne à l'autre.
            '\n' if quote != '`' => return None,
            c if c == quote => {
                let len = i + 1;
                // En Rust, « 'a » est une durée de vie, pas un texte.
                let rust = matches!(lang, "rust" | "rs" | "") && quote == '\'';
                let short = rest[1..i].chars().count() == 1 || rest[1..].starts_with('\\');
                return (!rust || short || lang.is_empty() && i > 3).then_some(len);
            }
            _ => {}
        }
    }
    None
}

/// Lignes ajoutées et retirées.
fn diff(code: &str) -> Vec<(Range<usize>, Token)> {
    let mut at = 0;
    let mut out = Vec::new();
    for line in code.split_inclusive('\n') {
        let token = match line.as_bytes()[0] {
            b'+' => Some(Token::Text),
            b'-' => Some(Token::Name),
            b'@' => Some(Token::Function),
            _ => None,
        };
        out.extend(token.map(|t| (at..at + line.trim_end().len(), t)));
        at += line.len();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(lang: &str, code: &str) -> String {
        let found = highlight(lang, code).into_iter().map(|(r, t)| {
            let sign = match t {
                Token::Keyword => 'k',
                Token::Text => 't',
                Token::Comment => 'c',
                Token::Number => 'n',
                Token::Function => 'f',
                Token::Type => 'T',
                Token::Name => 'N',
            };
            format!("{sign}:{}", &code[r])
        });
        found.collect::<Vec<_>>().join("|")
    }

    #[test]
    fn languages() {
        for (lang, code, wanted) in [
            (
                "rust",
                "fn a<'a>(x: &'a str) -> u8 { b('x', 0..10) } // é",
                "k:fn|f:a|T:str|T:u8|f:b|t:'x'|n:0|n:10|c:// é",
            ),
            (
                "JS",
                "const a = `x\n${1}`; /* b */ f(\"//\")",
                "k:const|t:`x\n${1}`|c:/* b */|f:f|t:\"//\"",
            ),
            (
                "python",
                "def f(x):\n  \"\"\"doc\n\"\"\"\n  return 1.5 # un",
                "k:def|f:f|c:\"\"\"doc\n\"\"\"|k:return|n:1.5|c:# un",
            ),
            (
                "json",
                "{\"a\": \"b\", \"c\": true}",
                "N:\"a\"|t:\"b\"|N:\"c\"|k:true",
            ),
            (
                "html",
                "<a href=\"b\">if</a><!-- c -->",
                "N:<a|T:href|t:\"b\"|N:>|N:</a|N:>|c:<!-- c -->",
            ),
            (
                "sql",
                "SELECT a FROM Bob -- x",
                "k:SELECT|k:FROM|T:Bob|c:-- x",
            ),
            ("diff", "+a\n-b\n c", "t:+a|N:-b"),
            ("bash", "echo $# # fin", "k:echo|c:# fin"),
        ] {
            assert_eq!(show(lang, code), wanted, "{lang}");
        }
    }

    #[test]
    fn plain_text_is_left_alone() {
        assert_eq!(show("", "if it is for you\nl'eau d'ici"), "");
        assert_eq!(show("inconnu", "let a = 1;"), "");
        assert_eq!(show("", "let a = 1;"), "k:let|n:1");
    }

    /// Rien ne se chevauche, même sur n'importe quoi, et c'est rapide.
    #[test]
    fn anything_goes() {
        let start = std::time::Instant::now();
        for seed in [
            "'", "\"é", "/*", "<a '", "`\\", "0..", "é1_#", "\"\"\"", "a'",
        ] {
            for lang in ["", "rust", "python", "html", "sql", "json", "diff"] {
                let code = format!("a();\n{}", seed.repeat(700));
                let mut at = 0;
                for (r, _) in highlight(lang, &code) {
                    assert!(r.start >= at && r.end > r.start && code.get(r.clone()).is_some());
                    at = r.end;
                }
            }
        }
        assert!(start.elapsed().as_secs() < 3, "{:?}", start.elapsed());
    }
}
