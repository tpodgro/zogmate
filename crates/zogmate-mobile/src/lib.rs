//! Le cœur de Zogmate sur un téléphone.
//!
//! Tout ce qui n'est pas de l'affichage est celui de l'application Windows : la
//! connexion, la voix, l'identité, les fichiers. L'application Android (dossier
//! `android/`) le pilote par une seule porte, [`Hub::call`] : un nom et du JSON.
//! Elle reçoit ce qui se passe par [`Host::event`], en JSON aussi, dans les mêmes
//! mots que le client web (`ServerMsg`).
//!
//! Le son, lui, passe à part, sans texte : voir `zogmate_client::device`.

mod account;
mod backdrop;
mod bridge;
mod calls;
mod hub;
mod purse;
mod text;

pub use hub::{Host, Hub};
