//! Code ami : ce qu'il faut pour ajouter quelqu'un sans serveur commun, même
//! s'il est hors ligne. Il contient son pseudo, son identité et sa clé de
//! rendez-vous, sous la forme `Pseudo@XXXX…`.
//!
//! Qui possède ce code peut envoyer une demande d'ami : on ne le donne qu'aux
//! personnes que l'on veut retrouver.

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const IDENTITY: usize = 32;
const RENDEZVOUS: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FriendCode {
    pub name: String,
    /// Identité, en hexadécimal.
    pub identity: String,
    /// Clé de rendez-vous, en hexadécimal.
    pub rendezvous: String,
}

fn unhex(text: &str, len: usize) -> Option<Vec<u8>> {
    if text.len() != len * 2 || !text.is_ascii() {
        return None;
    }
    (0..len)
        .map(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok())
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Contrôle d'un octet : repère une faute de frappe ou un code tronqué.
fn check(bytes: &[u8]) -> u8 {
    bytes
        .iter()
        .fold(0x5au8, |acc, b| acc.rotate_left(3) ^ b.wrapping_mul(31))
}

/// Fabrique mon code ami. `None` si l'identité ou la clé sont invalides.
pub fn encode(name: &str, identity: &str, rendezvous: &str) -> Option<String> {
    let mut bytes = unhex(identity, IDENTITY)?;
    bytes.extend(unhex(rendezvous, RENDEZVOUS)?);
    bytes.push(check(&bytes));
    let mut out = String::new();
    let (mut acc, mut bits) = (0u32, 0);
    for b in bytes {
        acc = (acc << 8) | b as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((acc >> bits) & 31) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(ALPHABET[((acc << (5 - bits)) & 31) as usize] as char);
    }
    let name: String = name
        .trim()
        .chars()
        .filter(|c| *c != '@' && !c.is_control())
        .take(32)
        .collect();
    Some(format!("{name}@{out}"))
}

/// Lit un code ami collé par l'utilisateur. `None` s'il n'en est pas un.
pub fn parse(input: &str) -> Option<FriendCode> {
    let (name, code) = input.trim().rsplit_once('@')?;
    let mut bytes = Vec::with_capacity(IDENTITY + RENDEZVOUS + 1);
    let (mut acc, mut bits) = (0u32, 0);
    for c in code.chars() {
        if c.is_whitespace() || c == '-' {
            continue;
        }
        // Lettres ambiguës ramenées au chiffre qui leur ressemble.
        let c = match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        };
        let value = ALPHABET.iter().position(|a| *a as char == c)? as u32;
        acc = (acc << 5) | value;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    if bytes.len() != IDENTITY + RENDEZVOUS + 1 {
        return None;
    }
    let sum = bytes.pop()?;
    if sum != check(&bytes) {
        return None;
    }
    let name: String = name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(32)
        .collect();
    Some(FriendCode {
        name: if name.is_empty() { "Ami".into() } else { name },
        identity: hex(&bytes[..IDENTITY]),
        rendezvous: hex(&bytes[IDENTITY..]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_round_trips() {
        let identity = "0123456789abcdef".repeat(4);
        let rendezvous = "a1b2c3d4e5".repeat(4);
        let code = encode(" Thomas ", &identity, &rendezvous).unwrap();
        assert!(code.starts_with("Thomas@"), "{code}");
        assert_eq!(
            parse(&code),
            Some(FriendCode {
                name: "Thomas".into(),
                identity: identity.clone(),
                rendezvous: rendezvous.clone(),
            })
        );
        // Minuscules, espaces et tirets sont tolérés.
        let (name, body) = code.split_once('@').unwrap();
        let spaced: String = body
            .to_lowercase()
            .as_bytes()
            .chunks(5)
            .map(|c| String::from_utf8_lossy(c).into_owned())
            .collect::<Vec<_>>()
            .join("-");
        assert_eq!(
            parse(&format!("  {name}@{spaced}\n")).unwrap().identity,
            identity
        );
    }

    #[test]
    fn mistakes_are_refused() {
        let identity = "ff".repeat(32);
        let rendezvous = "00".repeat(20);
        let code = encode("Léa", &identity, &rendezvous).unwrap();
        assert!(parse("TOMAZKI#EUW99").is_none());
        assert!(parse("Léa@").is_none());
        assert!(parse(&code[..code.len() - 2]).is_none());
        // Un caractère changé : le contrôle ne correspond plus.
        let mut wrong: Vec<char> = code.chars().collect();
        let i = wrong.len() - 10;
        wrong[i] = if wrong[i] == 'A' { 'B' } else { 'A' };
        assert!(parse(&wrong.into_iter().collect::<String>()).is_none());
        assert!(encode("x", "abc", &rendezvous).is_none());
    }
}
