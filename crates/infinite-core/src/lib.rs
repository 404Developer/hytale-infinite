//! Core of the Hytale: Infinite launcher, independent of any UI.
//!
//! * [`hytale`]       – find the Hytale install and the official Hytale Launcher
//! * [`instance`]     – isolated instances (own UserData: mods, worlds, configs)
//! * [`pack`]         – the Infinite pack format (`pack.json` / `.infpack`) and pack indexes
//! * [`pack_install`] – install/update packs, add CurseForge mods, export instances as packs
//! * [`curseforge`]   – CurseForge API client for Hytale
//! * [`launch`]       – hand-off to the official launcher (which handles install, sign-in, PLAY)
//! * [`news`]         – news feeds for the home screen

pub mod curseforge;
pub mod download;
pub mod error;
pub mod fsutil;
pub mod hytale;
pub mod instance;
pub mod launch;
pub mod modfile;
pub mod news;
pub mod pack;
pub mod pack_install;
pub mod paths;
pub mod progress;
pub mod settings;

pub use error::{Error, Result};
