//! Cœur du client Zogmate : réseau, audio, partage d'écran, transferts.

pub mod access;
pub mod account;
pub mod announcer;
pub mod audio;
pub mod camera;
pub mod clip;
pub mod courier;
pub mod device;
mod dsp;
#[cfg(windows)]
mod duplicate;
pub mod fed;
pub mod follow;
pub mod friendcode;
pub mod front;
pub mod giphy;
pub mod glance;
mod h264;
mod jitter;
mod link;
pub mod mic;
pub mod net;
mod opus;
mod panel;
#[cfg(windows)]
pub mod pins;
pub mod rescue;
pub mod saver;
pub mod scan;
pub mod screen;
pub mod session;
pub mod share_audio;
mod shelf;
pub mod sounds;
pub mod styles;
mod tone;
pub mod traffic;
pub mod tts;
pub mod update;
pub mod video;
pub mod voice;
