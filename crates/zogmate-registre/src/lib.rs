//! Registre des points de Zogmate.
//!
//! Un seul registre tient les soldes de tout le monde : les points suivent
//! donc la personne d'un serveur à l'autre, et ni une application ni un serveur
//! modifiés ne peuvent en fabriquer. Il ne connaît que des identités (le
//! SHA-256 du certificat de l'application), sans adresse ni mot de passe.
//!
//! * `rules` : barème, prix, parrainage, codes cadeaux.
//! * `ledger` : les comptes, reconstruits depuis un journal jamais réécrit.
//! * `pots`, `cash` : les mises d'un tournoi, et les caves d'un cashgame.
//! * `creators`, `clicks` : les codes créateur, et les clics sur leur lien.
//! * `medals` : les badges du profil.
//! * `feedback` : les idées et les problèmes envoyés, et ce qu'ils deviennent.
//! * `signed` : demandes signées par l'application, reçus signés par le registre.
//! * `follow` : prévient l'application dès que son compte change.
//! * `census` : combien de serveurs sont allumés, en mémoire seulement.
//! * `aliases` : les noms courts des serveurs, et quand ils se libèrent.
//! * `offers` : les demandes de serveur offert, et leur réponse.
//! * `rescue` : la copie de secours des comptes, illisible pour le registre.
//! * `http` : le service, à placer derrière un serveur web qui fournit le HTTPS.
//!
//! Limite connue : l'application est libre, une version modifiée peut donc
//! prétendre qu'on parle. Le registre mesure le temps avec sa propre horloge et
//! plafonne les gains : tricher ne rapporte pas plus qu'un usage normal.

pub mod aliases;
pub mod cash;
pub mod census;
pub mod clicks;
pub mod creators;
pub mod feedback;
pub mod follow;
pub mod http;
pub mod ledger;
pub mod medals;
pub mod moves;
pub mod offers;
pub mod pots;
pub mod rescue;
pub mod rules;
pub mod signed;

/// Secondes Unix.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

/// Alphabet des tags et des codes de Zogmate, sans lettres ambiguës.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Code aléatoire de `len` caractères (5 bits chacun).
pub fn random_code(len: usize) -> String {
    let mut bytes = vec![0u8; len];
    getrandom::fill(&mut bytes).expect("générateur aléatoire du système indisponible");
    bytes
        .iter()
        .map(|b| ALPHABET[(b & 31) as usize] as char)
        .collect()
}

/// Remet un code saisi à la main sous sa forme canonique.
pub fn normalize_code(input: &str) -> String {
    let letters: String = input.chars().filter(char::is_ascii_alphanumeric).collect();
    zogmate_proto::normalize_tag(&letters)
}
