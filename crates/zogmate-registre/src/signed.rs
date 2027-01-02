//! Ce qui est signé, dans les deux sens.
//!
//! L'application signe ses demandes avec la clé de son identité : personne ne
//! peut dépenser les points d'un autre. Le registre signe la liste des objets
//! débloqués : chacun la vérifie avec la clé publique du registre, sans le
//! contacter, et même quand il est éteint.

use crate::cash::Nets;
use crate::creators::Origin;
use crate::medals::Game;
use crate::offers;
use crate::rules::{First, Item, Quest, Topic};
use crate::{hex, unhex};
use anyhow::{Context, Result, anyhow, ensure};
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, ECDSA_P384_SHA384_ASN1_SIGNING};
use ring::signature::{ED25519, EcdsaKeyPair};
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey};
use serde::{Deserialize, Serialize};
use std::path::Path;
use zogmate_proto::alias::News;
use zogmate_proto::sparks::{CAVE, RECEIPT, TICKET, Ticket};

/// Préfixes : une signature faite pour un usage ne vaut pas pour un autre.
const REQUEST: &[u8] = b"zogmate-registre-1\n";
/// Devant les nouvelles d'un serveur qui a un alias.
const ALIAS: &[u8] = b"zogmate-alias-1\n";

/// Écart d'horloge toléré entre l'application et le registre.
pub const CLOCK_SKEW: u64 = 120;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Ouvre le compte (la personne a activé les points), ou rend son état.
    Open,
    /// Demande à être prévenu quand mon compte change (voir `follow`).
    Follow,
    /// Demande l'historique de mes Sparks.
    History,
    /// Nouvelle envoyée chaque minute passée en vocal à plusieurs.
    Beat {
        /// Salon, sous forme d'empreinte : il ne sert qu'à voir que deux
        /// personnes sont ensemble, le registre n'apprend pas lequel c'est.
        room: String,
        /// Mon écran est partagé et quelqu'un le regarde.
        #[serde(default)]
        shared: bool,
        /// Je joue à un jeu de Zogmate, la partie est en cours.
        #[serde(default)]
        game: bool,
        /// Combien nous sommes dans le salon, moi compris, sans dépasser
        /// `rules::CROWD_PEOPLE`. Zéro : une application d'avant la 0.30.0.
        #[serde(default)]
        people: u8,
    },
    First(First),
    /// Un défi du jour est réussi.
    Quest(Quest),
    /// J'ai gagné une partie de ce jeu, désignée par son numéro. Seuls les badges en
    /// tiennent compte.
    Won {
        game: Game,
        table: String,
    },
    /// Les badges que je montre sur ma carte. Vide : l'application choisit.
    Show(Vec<u8>),
    /// Code de parrainage reçu d'un ami.
    Sponsor(String),
    /// Code reçu en arrivant : celui d'un ami, ou celui d'un créateur.
    Invite {
        code: String,
        /// D'où vient cette copie de l'application, pour le suivi des créateurs.
        #[serde(default)]
        from: Origin,
    },
    Buy(Item),
    /// Pack de tenue, par son numéro : tous ses objets que je n'ai pas encore.
    Pack(u8),
    /// Je porte ces objets : achetés, ils ne se rendent plus que dans l'heure.
    Worn(Vec<Item>),
    /// Rend l'achat où se trouve cet objet, et reprend ce qu'il a coûté. Un pack se
    /// rend en entier.
    Return(Item),
    /// Code cadeau.
    Redeem(String),
    /// Donne mes Sparks à quelqu'un, désigné par son identité.
    Send {
        to: String,
        amount: u32,
    },
    /// Achète un objet pour quelqu'un, désigné par son identité. Que je l'aie ou
    /// non ne change rien : le mien reste à moi.
    Gift {
        to: String,
        item: Item,
    },
    /// Pareil pour un pack : les objets que cette personne n'a pas encore.
    GiftPack {
        to: String,
        pack: u8,
    },
    /// Achète un objet, pour moi ou pour quelqu'un, sans payer plus que `price` :
    /// à minuit la vitrine change, et le prix affiché n'est peut-être plus le bon.
    Deal {
        item: Item,
        price: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
    },
    /// Met un objet dans ma liste d'envies, ou l'en retire.
    Wish {
        item: Item,
        on: bool,
    },
    /// Choisit ce que je peux donner en un jour.
    SendLimit(u32),
    /// Choisit ce que je peux perdre au jeu en un jour. Rien : pas de limite.
    PlayLimit(Option<u32>),
    /// Dépose ma mise pour une partie, désignée par son numéro.
    Stake {
        table: String,
        amount: u32,
    },
    /// Pareil, pour une partie où plusieurs places sont payées. À part de `Stake` : un
    /// registre qui ne sait pas partager un pot refuse, au lieu de prendre la mise.
    StakeShared {
        table: String,
        amount: u32,
        places: u8,
    },
    /// Pareil, pour un jeu hors poker : les gagnants se partagent tout à parts égales.
    Wager {
        table: String,
        amount: u32,
    },
    /// La reprend, avant le début.
    Unstake {
        table: String,
    },
    /// Je suis toujours là. `players` : combien nous jouons, ou zéro avant le
    /// début.
    Playing {
        table: String,
        players: u8,
    },
    /// J'ai perdu.
    Concede {
        table: String,
    },
    /// J'ai gagné.
    Claim {
        table: String,
    },
    /// La partie est finie : les identités des places payées, dans l'ordre. Pour un jeu
    /// hors poker, tous ses gagnants, ou personne si elle s'est arrêtée avant la fin.
    Ranking {
        table: String,
        order: Vec<String>,
    },
    /// Remet ma mise dans un tournoi qui permet la recave. `entry` : la deuxième,
    /// la troisième...
    Rebuy {
        table: String,
        entry: u8,
    },
    /// Apporte des Sparks à une table de cashgame, qui en compte déjà `before`
    /// pour moi.
    Bring {
        table: String,
        amount: u32,
        before: u32,
    },
    /// Les comptes d'un cashgame après `hand` coups : gains et pertes de chacun.
    Books {
        table: String,
        hand: u32,
        nets: Nets,
    },
    /// Les mêmes, et je m'en vais avec ce qui me revient.
    CashOut {
        table: String,
        hand: u32,
        nets: Nets,
    },
    /// Une idée ou un problème, pour l'administrateur de Zogmate.
    Feedback {
        topic: Topic,
        text: String,
        /// Version de l'application.
        version: String,
        /// Mon pseudo, pour savoir à qui répondre. Vide : une application d'avant.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        name: String,
        /// Une capture d'écran, voir `feedback::pack`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        picture: Option<String>,
    },
    /// Où en est l'offre de serveurs, et ma demande (voir `offers`). Ni celle-ci ni
    /// les trois suivantes ne demandent un compte Sparks.
    Offer,
    /// Demande un serveur offert.
    AskServer(offers::Wish),
    /// Retire ma demande.
    CancelServer,
    /// Je suis administrateur de mon serveur : sa clé peut s'effacer.
    TookServer,
    /// L'administrateur de Zogmate (palier Admin) vient de choisir l'alias de ce
    /// serveur, désigné par son empreinte : il s'ouvre sans attendre.
    TrustServer(String),
    /// Garde la copie de secours de mon compte (voir `rescue`). `fresh` : avec un
    /// nouveau code, qui remplace l'ancien. Un compte Sparks n'est pas nécessaire.
    KeepRescue {
        place: String,
        sealed: String,
        fresh: bool,
    },
    /// Supprime cette copie.
    DropRescue,
    /// Efface le compte Sparks et tout ce que le registre en sait. La copie de
    /// secours, qui rend aussi les amis et les serveurs, se supprime à part.
    Erase,
}

#[derive(Debug, Serialize, Deserialize)]
struct Body {
    time: u64,
    nonce: String,
    action: Action,
}

/// Une demande telle qu'elle voyage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    /// Certificat de l'identité (DER, en hexadécimal).
    pub cert: String,
    /// Texte signé, au format JSON.
    pub body: String,
    pub signature: String,
}

/// Une demande dont la signature est bonne.
#[derive(Debug)]
pub struct Checked {
    pub identity: String,
    pub time: u64,
    pub nonce: String,
    pub action: Action,
}

fn prefixed(prefix: &[u8], text: &str) -> Vec<u8> {
    [prefix, text.as_bytes()].concat()
}

impl Request {
    /// Côté application : `key` est la clé PKCS#8 de l'identité.
    pub fn sign(cert: &[u8], key: &[u8], time: u64, action: Action) -> Result<Self> {
        let body = serde_json::to_string(&Body {
            time,
            nonce: crate::random_code(20),
            action,
        })?;
        Self::sign_text(REQUEST, cert, key, body)
    }

    /// Côté serveur : `key` est la clé de son certificat.
    pub fn sign_alias(
        cert: &[u8],
        key: &[u8],
        time: u64,
        name: Option<String>,
        quiet: Option<u64>,
    ) -> Result<Self> {
        let body = serde_json::to_string(&News {
            time,
            nonce: crate::random_code(20),
            name,
            quiet,
        })?;
        Self::sign_text(ALIAS, cert, key, body)
    }

    fn sign_text(prefix: &[u8], cert: &[u8], key: &[u8], body: String) -> Result<Self> {
        let rng = SystemRandom::new();
        // Les identités sont en P-384 ou, selon la version qui les a créées,
        // en P-256.
        let pair = [
            &ECDSA_P384_SHA384_ASN1_SIGNING,
            &ECDSA_P256_SHA256_ASN1_SIGNING,
        ]
        .into_iter()
        .find_map(|alg| EcdsaKeyPair::from_pkcs8(alg, key, &rng).ok())
        .context("clé d'identité illisible")?;
        let signature = pair
            .sign(&rng, &prefixed(prefix, &body))
            .map_err(|_| anyhow!("signature impossible"))?;
        Ok(Self {
            cert: hex(cert),
            body,
            signature: hex(signature.as_ref()),
        })
    }

    /// Vérifie la signature. La date et le rejeu se vérifient ensuite.
    pub fn check(&self) -> Result<Checked> {
        let identity = self.check_text(REQUEST)?;
        let body: Body = serde_json::from_str(&self.body).context("demande illisible")?;
        ensure!(body.nonce.len() <= 64, "demande illisible");
        Ok(Checked {
            identity,
            time: body.time,
            nonce: body.nonce,
            action: body.action,
        })
    }

    /// Pareil pour les nouvelles d'un serveur. Rend aussi son empreinte.
    pub fn check_alias(&self) -> Result<(String, News)> {
        let server = self.check_text(ALIAS)?;
        let news: News = serde_json::from_str(&self.body).context("demande illisible")?;
        ensure!(news.nonce.len() <= 64, "demande illisible");
        Ok((server, news))
    }

    /// L'identité de qui a signé ce texte, pour cet usage.
    fn check_text(&self, prefix: &[u8]) -> Result<String> {
        let cert = unhex(&self.cert).context("certificat illisible")?;
        let signature = unhex(&self.signature).context("signature illisible")?;
        let der = pki_types::CertificateDer::from(cert.as_slice());
        let holder =
            webpki::EndEntityCert::try_from(&der).map_err(|_| anyhow!("certificat illisible"))?;
        let message = prefixed(prefix, &self.body);
        let known = [
            webpki::ring::ECDSA_P384_SHA384,
            webpki::ring::ECDSA_P256_SHA256,
        ]
        .into_iter()
        .any(|alg| holder.verify_signature(alg, &message, &signature).is_ok());
        ensure!(known, "signature fausse");
        Ok(zogmate_proto::identity_of(&cert))
    }
}

/// Ce que quelqu'un a débloqué.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unlocked {
    pub identity: String,
    /// Tout est débloqué, objets à venir compris.
    pub all: bool,
    pub items: Vec<Item>,
    /// Jour d'ouverture du compte, depuis 1970 (UTC). L'heure ne regarde personne.
    /// Rien : pas de compte, ou un registre d'avant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<u64>,
    /// Le compte était là au tout début (`rules::ALPHA_UNTIL`) : il a le badge des
    /// premiers.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub alpha: bool,
    /// Numéros de mes badges, sans ceux que l'ancienneté donne (voir `medals`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub badges: Vec<u8>,
    /// Ceux que j'ai choisi de montrer sur ma carte. Vide : je n'ai rien choisi.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shown: Vec<u8>,
    /// Ma liste d'envies : on la voit pour savoir quoi m'offrir.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wishes: Vec<Item>,
}

/// `Unlocked`, signé par le registre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    pub body: String,
    pub signature: String,
}

impl Receipt {
    /// Contenu du reçu, s'il vient bien du registre et concerne `identity`.
    pub fn check(&self, registre: &[u8], identity: &str) -> Option<Unlocked> {
        let signature = unhex(&self.signature)?;
        UnparsedPublicKey::new(&ED25519, registre)
            .verify(&prefixed(RECEIPT, &self.body), &signature)
            .ok()?;
        let unlocked: Unlocked = serde_json::from_str(&self.body).ok()?;
        (unlocked.identity == identity).then_some(unlocked)
    }
}

/// Clé du registre. La perdre rend tous les reçus invalides.
pub struct Seal(Ed25519KeyPair);

impl Seal {
    pub fn load_or_generate(dir: &Path) -> Result<Self> {
        let path = dir.join("registre.key");
        let der = match std::fs::read(&path) {
            Ok(der) => der,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let doc = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
                    .map_err(|_| anyhow!("création de la clé impossible"))?;
                write_private(&path, doc.as_ref())?;
                doc.as_ref().to_vec()
            }
            Err(e) => return Err(e).context("lecture de registre.key"),
        };
        Ed25519KeyPair::from_pkcs8(&der)
            .map(Self)
            .map_err(|_| anyhow!("registre.key est abîmé"))
    }

    pub fn public(&self) -> Vec<u8> {
        self.0.public_key().as_ref().to_vec()
    }

    pub fn receipt(&self, unlocked: &Unlocked) -> Receipt {
        let body = serde_json::to_string(unlocked).expect("reçu sérialisable");
        let signature = hex(self.0.sign(&prefixed(RECEIPT, &body)).as_ref());
        Receipt { body, signature }
    }

    /// Preuve d'une mise, que le serveur de la partie vérifie.
    pub fn ticket(&self, ticket: &Ticket) -> Receipt {
        self.stamp(TICKET, ticket)
    }

    /// Preuve d'une recave, ou de ce qui est apporté à un cashgame.
    pub fn cave(&self, ticket: &Ticket) -> Receipt {
        self.stamp(CAVE, ticket)
    }

    fn stamp(&self, kind: &[u8], ticket: &Ticket) -> Receipt {
        let body = serde_json::to_string(ticket).expect("mise sérialisable");
        let signature = hex(self.0.sign(&prefixed(kind, &body)).as_ref());
        Receipt { body, signature }
    }
}

/// Crée un fichier lisible par ce seul compte, sans jamais écraser l'existant.
pub fn write_private(path: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options
        .open(path)
        .with_context(|| format!("création de {}", path.display()))?;
    file.write_all(data)?;
    file.sync_all()?;
    Ok(())
}
