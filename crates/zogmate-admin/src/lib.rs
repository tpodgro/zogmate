//! Panel d'administration de Zogmate, pour une seule personne.
//!
//! Il donne des ordres au registre des Sparks, qui tourne sur la même machine :
//! codes cadeaux, comptes, vue d'ensemble. C'est un programme à part, avec son
//! propre utilisateur : même percé, il n'a pas la clé qui signe les objets.
//!
//! * `access` : la clé d'accès et le code à usage unique du téléphone.
//! * `guard` : essais limités, sessions, confirmation des changements.
//! * `mail` : la boîte mail de Zogmate, lue et tenue à jour depuis le panel.
//! * `offers` : les serveurs prêtés sur ce VPS, par un outil à part.
//! * `panel` : les pages et les ordres, derrière un serveur web en HTTPS.

pub mod access;
pub mod guard;
pub mod mail;
pub mod offers;
pub mod panel;
