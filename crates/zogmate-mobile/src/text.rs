//! Un message, découpé pour l'affichage : mise en forme, adresses, tags.

use serde_json::{Value, json};
use zogmate_proto::format::{self, BlockKind, INKS};
use zogmate_proto::{find_mentions, find_message_links, find_web_links};

/// Position en caractères UTF-16, ceux des textes de Kotlin.
fn units(text: &str, byte: usize) -> usize {
    text[..byte].encode_utf16().count()
}

pub fn blocks(text: &str, names: &[String]) -> Value {
    let blocks = format::format_text(text).into_iter().map(|b| {
        let at = |r: &std::ops::Range<usize>| [units(&b.text, r.start), units(&b.text, r.end)];
        let styles: Vec<Value> = (b.styles.iter())
            .map(|(r, s)| {
                let mut v = json!({ "at": at(r) });
                for (name, on) in [
                    ("bold", s.bold),
                    ("italic", s.italic),
                    ("underline", s.underline),
                    ("strike", s.strike),
                    ("code", s.code),
                ] {
                    if on {
                        v[name] = json!(true);
                    }
                }
                for (name, ink) in [("ink", s.ink), ("back", s.back)] {
                    if let Some(i) = ink {
                        v[name] = json!(INKS[i as usize % INKS.len()]);
                    }
                }
                if let Some(t) = s.token {
                    v["token"] = json!(format!("{t:?}").to_lowercase());
                }
                v
            })
            .collect();
        let plain = b.kind == BlockKind::Code;
        let inner = find_message_links(&b.text);
        let links: Vec<Value> = if plain {
            Vec::new()
        } else {
            let web = find_web_links(&b.text)
                .into_iter()
                .map(|(r, url)| json!({ "at": at(&r), "url": url }));
            let ours = inner.iter().map(
                |l| json!({ "at": at(&l.bytes), "server": l.address, "tag": l.tag, "id": l.id }),
            );
            web.chain(ours).collect()
        };
        let mentions: Vec<Value> = if plain {
            Vec::new()
        } else {
            find_mentions(&b.text, names)
                .into_iter()
                .map(|(r, i)| json!({ "at": at(&r), "who": i }))
                .collect()
        };
        json!({
            "kind": match b.kind {
                BlockKind::Text => "text",
                BlockKind::Quote => "quote",
                BlockKind::Code => "code",
            },
            "text": b.text, "lang": b.lang,
            "styles": styles, "links": links, "mentions": mentions,
        })
    });
    Value::Array(blocks.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_are_the_ones_of_kotlin() {
        let b = blocks("é😀 **gras** @Léa https://zogmate.com", &["Léa".into()]);
        let b = &b[0];
        assert_eq!(b["text"], "é😀 gras @Léa https://zogmate.com");
        assert_eq!(b["styles"][0]["at"], json!([4, 8]));
        assert_eq!(b["styles"][0]["bold"], true);
        assert_eq!(b["mentions"][0]["at"], json!([9, 13]));
        assert_eq!(b["links"][0]["at"], json!([14, 33]));
    }

    #[test]
    fn code_has_neither_links_nor_mentions() {
        let b = blocks(
            "```rust\nlet a = \"https://a.fr @Léa\";\n```",
            &["Léa".into()],
        );
        assert_eq!(b[0]["kind"], "code");
        assert_eq!(b[0]["links"], json!([]));
        assert_eq!(b[0]["mentions"], json!([]));
        assert!(!b[0]["styles"].as_array().unwrap().is_empty());
    }
}
