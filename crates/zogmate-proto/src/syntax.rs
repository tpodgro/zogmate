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

/// Indices de chaque langage, et leur poids. Le code est lu sans ses retraits,
/// un saut de ligne devant et derrière : « \\nfn » est un début de ligne.
const CLUES: [(&str, &[(u32, &str)]); 22] = [
    (
        "php",
        &[
            (6, "<?php"),
            (4, "$this->"),
            (4, "$_"),
            (2, "echo $"),
            (2, "\n$"),
            (1, ";\n"),
            (1, "function "),
        ],
    ),
    (
        "rust",
        &[
            (3, "\nfn "),
            (3, "\npub fn "),
            (3, "fn main()"),
            (3, "let mut "),
            (3, "\nimpl "),
            (4, "println!("),
            (1, "-> "),
            (1, "::"),
            (2, "&str"),
            (2, "&mut "),
            (2, "&self"),
            (1, "\nuse "),
            (3, "#["),
            (1, "\nmatch "),
            (2, "Some("),
            (3, ".unwrap()"),
            (3, "\npub struct "),
            (3, "\npub enum "),
            (2, ": usize"),
            (2, ": u8"),
            (2, ": u32"),
            (2, ": i32"),
            (2, ": f32"),
            (2, "vec!["),
            (1, "\nlet "),
        ],
    ),
    (
        "c++",
        &[
            (2, "#include <"),
            (4, "std::"),
            (3, "cout <<"),
            (4, "\nusing namespace "),
            (3, "\ntemplate"),
            (3, "#include <iostream>"),
            (1, "int main("),
            (2, "nullptr"),
            (1, "public:\n"),
        ],
    ),
    (
        "c",
        &[
            (2, "#include <"),
            (2, "#include \""),
            (3, "<stdio.h>"),
            (3, "<stdlib.h>"),
            (2, "int main("),
            (2, "printf(\""),
            (2, "malloc("),
            (1, "NULL"),
            (1, "char *"),
            (2, "\ntypedef "),
            (1, "\nint "),
            (1, "\nvoid "),
            (1, "\nstruct "),
            (1, "#define "),
            (1, ";\n"),
        ],
    ),
    (
        "csharp",
        &[
            (4, "\nusing System"),
            (4, "Console.Write"),
            (2, "\nnamespace "),
            (4, "get; set;"),
            (3, "static void Main"),
            (2, "string[] args"),
            (1, "public class "),
            (1, "\nvar "),
            (1, ";\n"),
        ],
    ),
    (
        "java",
        &[
            (4, "System.out."),
            (4, "\nimport java"),
            (4, "static void main("),
            (1, "\npackage "),
            (3, "@Override"),
            (2, "public class "),
            (2, "private final "),
            (2, "String "),
            (1, ";\n"),
        ],
    ),
    (
        "javascript",
        &[
            (2, "const "),
            (2, "\nlet "),
            (2, "=> "),
            (2, "=>\n"),
            (2, "function "),
            (3, "console.log("),
            (2, "document."),
            (2, "window."),
            (3, "==="),
            (3, "!=="),
            (2, "\nexport "),
            (2, "require("),
            (1, "async "),
            (1, "await "),
            (1, "\nimport "),
            (2, "} from "),
            (1, "undefined"),
            (2, "\nvar "),
            (1, ";\n"),
        ],
    ),
    (
        "python",
        &[
            (3, "\ndef "),
            (3, "\nasync def "),
            (2, "\nclass "),
            (3, "):\n"),
            (3, "\nelif "),
            (1, "\nimport "),
            (1, "\nfrom "),
            (1, " import "),
            (3, "\nprint("),
            (2, "self."),
            (3, "self,"),
            (1, " None"),
            (1, " True"),
            (3, "__init__"),
            (4, "__name__"),
            (2, "\nexcept"),
            (3, " in range("),
            (2, "\nelse:\n"),
            (2, "lambda "),
            (3, "\nwith open("),
        ],
    ),
    (
        "go",
        &[
            (3, "\npackage "),
            (3, "\nfunc "),
            (3, ":= "),
            (3, "fmt."),
            (3, "\nimport ("),
            (4, "err != nil"),
            (1, "\ndefer "),
            (1, "chan "),
        ],
    ),
    (
        "swift",
        &[
            (2, "\nfunc "),
            (4, "\nguard let "),
            (4, "\nimport Foundation"),
            (4, "\nimport SwiftUI"),
            (4, "\nimport UIKit"),
            (4, ": some View"),
            (2, "\nlet "),
            (1, "\nif let "),
            (1, ") -> "),
            (1, "\nprint("),
            (2, ": String"),
            (1, "\nstruct "),
            (2, "\n@State"),
        ],
    ),
    (
        "kotlin",
        &[
            (4, "\nfun "),
            (2, "\nval "),
            (1, "\nvar "),
            (1, "println("),
            (4, "\ndata class "),
            (4, "\noverride fun "),
            (3, "\nfun main("),
        ],
    ),
    (
        "scala",
        &[
            (4, "\ncase class "),
            (3, "\nobject "),
            (2, "\nval "),
            (2, "\ndef "),
            (4, "extends App"),
            (1, "println("),
        ],
    ),
    (
        "ruby",
        &[
            (3, "\nend\n"),
            (3, "\nputs "),
            (3, "\nrequire '"),
            (2, "\ndef "),
            (4, ".each do |"),
            (4, "\nattr_"),
            (2, " do |"),
            (1, "\nmodule "),
            (2, "\nelsif "),
        ],
    ),
    (
        "lua",
        &[
            (4, "\nlocal "),
            (2, "\nend\n"),
            (2, " then\n"),
            (1, "\nfunction "),
            (2, " ~= "),
            (1, "\nprint("),
            (3, "ipairs("),
        ],
    ),
    (
        "powershell",
        &[
            (4, "\nGet-"),
            (3, "\nSet-"),
            (3, "\nNew-"),
            (4, "Write-Host"),
            (3, "-Object "),
            (4, "$env:"),
            (2, "\nparam("),
            (2, " -Path "),
            (1, "\n$"),
        ],
    ),
    (
        "bash",
        &[
            (5, "#!/bin/"),
            (5, "#!/usr/bin/env bash"),
            (5, "\nsudo "),
            (3, "\napt "),
            (3, "\ncd "),
            (2, "\necho "),
            (4, "\nfi\n"),
            (4, "; then\n"),
            (3, "\ndone\n"),
            (1, "\nexport "),
            (2, "\nnpm "),
            (4, "\nnpm install"),
            (4, "\nnpm i "),
            (4, "\nnpm run "),
            (4, "\nnpm start"),
            (2, "\ngit "),
            (4, "\ngit clone "),
            (4, "\ngit add "),
            (4, "\ngit commit"),
            (4, "\ngit push"),
            (4, "\ngit pull"),
            (4, "\ngit checkout "),
            (4, "\ngit status"),
            (4, "\ndocker "),
            (4, "\ncargo "),
            (4, "\npip "),
            (4, "\ncurl "),
            (4, "\nmkdir "),
            (3, "\n$ "),
            (1, " && "),
            (1, " | "),
            (2, "$("),
            (4, "\nsystemctl "),
            (4, "\nchmod "),
            (4, "\nssh "),
            (3, "\nrm "),
            (4, "\npython3 "),
        ],
    ),
    (
        "dockerfile",
        &[
            (4, "\nFROM "),
            (3, "\nRUN "),
            (3, "\nCOPY "),
            (3, "\nWORKDIR "),
            (3, "\nCMD "),
            (3, "\nENTRYPOINT "),
            (2, "\nENV "),
            (3, "\nEXPOSE "),
        ],
    ),
    (
        "nginx",
        &[
            (5, "\nserver {"),
            (5, "proxy_pass "),
            (3, "\nlocation "),
            (4, "server_name "),
            (2, "\nlisten "),
        ],
    ),
    (
        "css",
        &[
            (3, "px;"),
            (2, "color:"),
            (1, "margin"),
            (1, "padding"),
            (3, "display:"),
            (1, "{\n"),
            (4, "@media "),
            (1, "font-"),
            (1, "\n."),
            (3, "var(--"),
            (3, "\n:root"),
        ],
    ),
    (
        "toml",
        &[
            (5, "\n[package]"),
            (5, "\n[dependencies]"),
            (1, "\n["),
            (1, "]\n"),
            (1, " = "),
            (1, " = \""),
        ],
    ),
    (
        "yaml",
        &[
            (1, "\n- "),
            (2, "\nversion:"),
            (4, "\nservices:"),
            (2, "\nimage:"),
            (2, "\nname:"),
            (2, "\non:"),
            (2, "\nports:"),
            (4, "\njobs:"),
            (4, "\nsteps:"),
            (2, "\n---\n"),
            (5, "\napiVersion:"),
            (3, "\n- name:"),
            (1, ":\n"),
            (2, "\nenvironment:"),
            (4, "\nruns-on:"),
        ],
    ),
    (
        "sql",
        &[
            (3, "\nselect "),
            (1, "from "),
            (5, "\ninsert into "),
            (1, "\nupdate "),
            (1, " set "),
            (5, "\ncreate table "),
            (5, "\nalter table "),
            (5, "\ndelete from "),
            (1, "where "),
            (1, " join "),
            (1, ";\n"),
            (4, "\ncreate index "),
        ],
    ),
];

/// Ce qui fait d'un JavaScript du TypeScript.
const TS_CLUES: [&str; 10] = [
    "\ninterface ",
    "\nexport interface ",
    "\ntype ",
    "\nexport type ",
    ": string",
    ": number",
    ": boolean",
    ": void",
    " as const",
    "Promise<",
];

/// Un seul indice léger ne suffit pas à nommer un langage.
const SURE: u32 = 3;
/// Un texte collé ne devient un bloc de code que si on ne peut pas s'y tromper.
const PASTED: u32 = 6;

/// Le langage de `code`, d'après ce qu'on y trouve, et la force de l'indice.
fn guess(code: &str) -> (&'static str, u32) {
    let mut lean = String::with_capacity(code.len() + 2);
    lean.push('\n');
    for line in code.trim().lines() {
        lean.push_str(line.trim());
        lean.push('\n');
    }
    let has = |t: &str| lean.contains(t);
    let body = lean.trim();
    if has("\n@@ -") || has("\ndiff --git ") || (has("\n--- ") && has("\n+++ ")) {
        return ("diff", 9);
    }
    let within = |a, b| body.starts_with(a) && body.ends_with(b);
    if (within('{', '}') || within('[', ']'))
        && (has("\":") || has("\" :"))
        && !has(";\n")
        && !has("=>")
    {
        return ("json", 9);
    }
    if within('<', '>') && !has("<?php") && (has("</") || has("/>") || has("<!")) {
        return (if has("<?xml") { "xml" } else { "html" }, 9);
    }
    let small = lean.to_lowercase();
    let mut best = ("", 0);
    for (name, clues) in CLUES {
        let text = if name == "sql" { &small } else { &lean };
        let found = clues.iter().filter(|(_, t)| text.contains(t));
        let score = found.map(|(n, _)| n).sum();
        if score > best.1 {
            best = (name, score);
        }
    }
    if best.0 == "javascript" && TS_CLUES.iter().any(|t| has(t)) {
        best.0 = "typescript";
    }
    best
}

/// Le langage de `code`, ou rien si on ne le reconnaît pas.
pub fn detect(code: &str) -> &'static str {
    let (lang, score) = guess(code);
    if score >= SURE { lang } else { "" }
}

/// Ce texte collé est-il, à coup sûr, du code de plusieurs lignes ?
pub fn is_code(text: &str) -> bool {
    text.trim().contains('\n') && !text.contains("```") && guess(text).1 >= PASTED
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
    fn languages_are_recognized() {
        for (lang, code) in [
            ("rust", "fn main() {\n    let x = 1;\n}"),
            ("rust", "const MAX: usize = 3;\nimpl Foo for Bar {}"),
            ("c++", "#include <iostream>\nint main() { std::cout << 1; }"),
            (
                "c",
                "#include <stdio.h>\nint main(void) {\n  printf(\"a\");\n}",
            ),
            (
                "csharp",
                "using System;\nclass A { static void Main() { Console.WriteLine(1); } }",
            ),
            (
                "java",
                "public class A {\n  public static void main(String[] a) {\n    System.out.println(1);\n  }\n}",
            ),
            ("javascript", "const a = 1;\nconsole.log(a);"),
            (
                "javascript",
                "import React from 'react';\nexport default () => <a href=\"b\">c</a>;",
            ),
            (
                "typescript",
                "interface A { b: string }\nconst a = (x: number) => x;",
            ),
            ("python", "def f(x):\n    return x\n\nprint(f(1))"),
            ("python", "import os\nfor i in range(3):\n    print(i)"),
            ("go", "package main\nfunc main() { x := 1 }"),
            (
                "swift",
                "func hi(name: String) -> String {\n  return name\n}",
            ),
            ("kotlin", "fun main() {\n  val a = 1\n  println(a)\n}"),
            ("ruby", "def hi\n  puts 'a'\nend"),
            ("lua", "local x = 1\nif x then\n  print(x)\nend"),
            ("php", "<?php\n$a = 1;\necho $a;"),
            (
                "powershell",
                "Get-ChildItem -Path C:\\ | Where-Object { $_.Length }",
            ),
            ("bash", "sudo apt update && sudo apt install nginx"),
            ("bash", "if [ -f a ]; then\n  echo a\nfi"),
            ("dockerfile", "FROM rust:1\nWORKDIR /app\nCMD [\"a\"]"),
            (
                "nginx",
                "server {\n  listen 80;\n  location / { proxy_pass http://a; }\n}",
            ),
            ("css", ".a {\n  color: red;\n  margin: 4px;\n}"),
            ("toml", "[package]\nname = \"a\""),
            ("yaml", "services:\n  web:\n    image: nginx"),
            ("sql", "select a from b where c = 1;"),
            ("json", "{\n  \"a\": [1, 2]\n}"),
            ("html", "<div>\n  <p>a</p>\n</div>"),
            ("diff", "@@ -1 +1 @@\n-a\n+b"),
            ("", "Salut, on se voit à 15h ?"),
            ("", "Courses :\n- lait\n- pain"),
        ] {
            assert_eq!(detect(code), lang, "{code}");
        }
    }

    #[test]
    fn only_sure_code_is_wrapped() {
        assert!(is_code("fn main() {\n    println!(\"a\");\n}"));
        assert!(is_code("def f(x):\n    return x\nprint(f(1))"));
        for text in [
            "Salut !\nRendez-vous : 15h\nLieu : chez moi",
            "Liste:\n- a\n- b\nname: Bob",
            "Select a game from the list\nwhere you want to play",
            "git est installé\nnpm aussi",
            "println!(\"a\");",
            "```\nfn main() {\n    println!(\"a\");\n}\n```",
        ] {
            assert!(!is_code(text), "{text}");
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
