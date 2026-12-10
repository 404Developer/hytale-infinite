//! Core of the Hytale: Infinite launcher, independent of any UI.
//!
//! * [`hytale`]       – find the Hytale install and the official Hytale Launcher
//! * [`instance`]     – instances, each with its own UserData (mods, worlds, configs)
//! * [`pack`]         – the Infinite pack format (`pack.json` / `.infpack`) and pack indexes
//! * [`pack_install`] – install/update packs, add CurseForge mods, export instances as packs
//! * [`curseforge`]   – CurseForge API client for Hytale
//! * [`launch`]       – starting the game through the official launcher (install, sign-in, PLAY)
//! * [`pack_folders`] – an instance's mods, worlds and configs standing in for the player's own while it plays
//! * [`official_launcher`] – drive the official launcher out of sight, so PLAY is one click
//! * [`game_window`]  – the game's window and its title
//! * [`menu_logo`]    – our animated logo built into Hytale's main menu while the official pack runs
//! * [`mod_fit`]      – whether an instance's mods are made for the Hytale that's installed
//! * [`mods_note`]    – a note on Hytale's world Mods tab while the official pack runs
//! * [`ui_files`]     – Hytale's interface files, and lines of ours added to them for a while
//! * [`world_mods`]   – an instance's mods on in its worlds, each world keeping the player's choices
//! * [`all_mods`]     – the All mods row, which ticks every mod in a world's settings at once
//! * [`news`]         – news feeds for the home screen

pub mod all_mods;
pub mod curseforge;
pub mod download;
pub mod error;
pub mod fsutil;
pub mod game_window;
pub mod hytale;
pub mod instance;
pub mod launch;
pub mod menu_logo;
pub mod mod_fit;
pub mod modfile;
pub mod mods_note;
pub mod news;
pub mod official_launcher;
pub mod pack;
pub mod pack_folders;
pub mod pack_install;
pub mod paths;
pub mod progress;
pub mod settings;
pub mod ui_files;
#[cfg(windows)]
mod win32;
pub mod world_mods;

pub use error::{Error, Result};
