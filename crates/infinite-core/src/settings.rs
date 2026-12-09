//! Launcher settings (`settings.json` in the launcher data folder).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::fsutil::{read_json, write_json_pretty};
use crate::paths::AppPaths;

/// A CurseForge API key baked in at build time (`INFINITE_CURSEFORGE_API_KEY=... cargo build`).
/// A key entered in Settings takes precedence.
pub const BUILD_CURSEFORGE_API_KEY: Option<&str> = option_env!("INFINITE_CURSEFORGE_API_KEY");

/// The official pack list, shown until the player changes their pack lists in Settings.
pub const DEFAULT_PACK_INDEX: &str =
    "https://raw.githubusercontent.com/404Developer/hytale-infinite/main/pack-index/index.json";

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum AfterLaunch {
    /// Keep the launcher window open while Hytale runs.
    #[default]
    KeepOpen,
    /// Minimize the launcher while Hytale runs.
    Minimize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Override for the Hytale data folder (`%APPDATA%\Hytale` by default).
    pub hytale_data_dir: Option<PathBuf>,
    /// Override for the official Hytale Launcher executable.
    pub official_launcher_path: Option<PathBuf>,
    /// CurseForge API key (https://console.curseforge.com). Falls back to the build-time key.
    pub curseforge_api_key: Option<String>,
    /// Pack index URLs. Anyone can host an index; see docs/PACK_FORMAT.md.
    pub pack_indexes: Vec<String>,
    /// News feed shown for the vanilla game (JSON, see docs/PACK_FORMAT.md#news-feed).
    pub news_feed: Option<String>,
    /// Last selected launch target: `vanilla` or an instance id.
    pub last_target: Option<String>,
    pub after_launch: AfterLaunch,
    pub max_concurrent_downloads: u32,
    /// Offer beta/alpha files when adding mods from CurseForge.
    pub include_prerelease_files: bool,
    /// Call Hytale's window "Hytale: Infinite" while it runs from here (Windows).
    pub rename_game_window: bool,
    /// Show the animated logo over Hytale's on its main menu, in a window of the launcher's own
    /// (Windows).
    pub show_menu_logo: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hytale_data_dir: None,
            official_launcher_path: None,
            curseforge_api_key: None,
            pack_indexes: vec![DEFAULT_PACK_INDEX.to_string()],
            news_feed: None,
            last_target: None,
            after_launch: AfterLaunch::KeepOpen,
            max_concurrent_downloads: 6,
            include_prerelease_files: false,
            rename_game_window: true,
            show_menu_logo: true,
        }
    }
}

impl Settings {
    /// Load settings; a missing file yields defaults, a corrupt one is set aside and replaced.
    pub fn load(paths: &AppPaths) -> Settings {
        let file = paths.settings_file();
        if !file.exists() {
            return Settings::default();
        }
        match read_json::<Settings>(&file) {
            Ok(s) => s.normalized(),
            Err(err) => {
                tracing::warn!("settings.json is unreadable ({err}); starting from defaults");
                let _ = std::fs::rename(&file, file.with_extension("json.corrupt"));
                Settings::default()
            }
        }
    }

    pub fn save(&self, paths: &AppPaths) -> Result<()> {
        write_json_pretty(&paths.settings_file(), &self.clone().normalized())
    }

    /// Trim strings, drop empty values and clamp numbers.
    pub fn normalized(mut self) -> Self {
        fn clean(s: Option<String>) -> Option<String> {
            s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
        }
        fn clean_path(p: Option<PathBuf>) -> Option<PathBuf> {
            p.filter(|v| !v.as_os_str().is_empty())
        }
        self.curseforge_api_key = clean(self.curseforge_api_key);
        self.news_feed = clean(self.news_feed);
        self.last_target = clean(self.last_target);
        self.hytale_data_dir = clean_path(self.hytale_data_dir);
        self.official_launcher_path = clean_path(self.official_launcher_path);
        let mut seen = std::collections::HashSet::new();
        self.pack_indexes = self
            .pack_indexes
            .into_iter()
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty() && seen.insert(u.clone()))
            .collect();
        self.max_concurrent_downloads = self.max_concurrent_downloads.clamp(1, 16);
        self
    }

    /// The effective CurseForge key: the user's, else the one compiled in.
    pub fn curseforge_key(&self) -> Option<String> {
        self.curseforge_api_key
            .clone()
            .or_else(|| BUILD_CURSEFORGE_API_KEY.map(str::to_string))
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
    }
}
