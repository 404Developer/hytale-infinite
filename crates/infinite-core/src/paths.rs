//! Where the launcher keeps its own data (never inside the Hytale folder).

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, IoContext, Result};

/// Folder name under the OS data dir (`%APPDATA%` on Windows). No spaces, because the
/// instance `UserData` path is handed to the game.
pub const APP_DIR_NAME: &str = "HytaleInfinite";

/// Environment variable naming another folder to use instead, so a launcher being worked on can be
/// tried out away from your own instances.
pub const DATA_DIR_VARIABLE: &str = "HYTALE_INFINITE_DATA";

#[derive(Debug, Clone)]
pub struct AppPaths {
    root: PathBuf,
}

impl AppPaths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// `%APPDATA%\HytaleInfinite` on Windows, `~/Library/Application Support/HytaleInfinite` on
    /// macOS, `~/.local/share/HytaleInfinite` on Linux.
    pub fn default_location() -> Result<Self> {
        if let Some(dir) = std::env::var_os(DATA_DIR_VARIABLE).filter(|d| !d.is_empty()) {
            return Ok(Self::new(dir));
        }
        dirs::data_dir()
            .map(|d| Self::new(d.join(APP_DIR_NAME)))
            .ok_or_else(|| Error::other("Could not determine the user data directory"))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn instances(&self) -> PathBuf {
        self.root.join("instances")
    }
    pub fn cache(&self) -> PathBuf {
        self.root.join("cache")
    }
    /// Content-addressed download cache shared by all instances.
    pub fn file_cache(&self) -> PathBuf {
        self.cache().join("files")
    }
    /// Extracted pack archives, keyed by pack id and version.
    pub fn pack_cache(&self) -> PathBuf {
        self.cache().join("packs")
    }
    pub fn temp(&self) -> PathBuf {
        self.cache().join("tmp")
    }
    pub fn state(&self) -> PathBuf {
        self.root.join("state")
    }
    pub fn settings_file(&self) -> PathBuf {
        self.root.join("settings.json")
    }
    pub fn launch_session_file(&self) -> PathBuf {
        self.state().join("launch-session.json")
    }

    pub fn ensure(&self) -> Result<()> {
        for dir in [self.instances(), self.file_cache(), self.pack_cache(), self.temp(), self.state()] {
            fs::create_dir_all(&dir).at(&dir)?;
        }
        Ok(())
    }
}
