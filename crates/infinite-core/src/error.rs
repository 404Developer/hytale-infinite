use std::path::{Path, PathBuf};

/// Every fallible operation in the core library returns this error type.
///
/// [`Error::code`] gives a stable machine-readable identifier the UI can branch on
/// (for example to show "close the official launcher" instead of a generic failure).
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    IoPlain(#[from] std::io::Error),
    #[error("Invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Invalid JSON in {path}: {source}")]
    JsonFile {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("Network error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("HTTP {status} from {url}")]
    HttpStatus { status: u16, url: String },
    #[error("Archive error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("No CurseForge API key is configured. Add one in Settings.")]
    CurseForgeKeyMissing,
    #[error("CurseForge API error ({status}): {message}")]
    CurseForgeApi { status: u16, message: String },
    #[error("Hytale data folder not found at {0}. Install Hytale with the official Hytale Launcher first.")]
    HytaleNotFound(PathBuf),
    #[error("The official Hytale Launcher could not be found. Set its location in Settings.")]
    OfficialLauncherNotFound,
    #[error(
        "The official Hytale Launcher is open. Close it, then press Play again so it can be switched to the selected pack."
    )]
    OfficialLauncherRunning,
    #[error("Hytale is already running.")]
    GameRunning,
    #[error("Instance not found: {0}")]
    InstanceNotFound(String),
    #[error("Mod not found in this instance: {0}")]
    ModNotFound(String),
    #[error("This mod is required by the pack and can't be disabled or removed: {0}")]
    ModRequired(String),
    #[error("Invalid pack: {0}")]
    InvalidPack(String),
    #[error("Unsafe path in pack or archive: {0}")]
    UnsafePath(String),
    #[error("Download of {file} failed verification: expected {algo} {expected}, got {actual}")]
    HashMismatch { file: String, algo: &'static str, expected: String, actual: String },
    #[error("Another operation is already running for {0}")]
    Busy(String),
    #[error("{0}")]
    Other(String),
}

impl Error {
    /// Stable identifier for the frontend.
    pub fn code(&self) -> &'static str {
        match self {
            Error::Io { .. } | Error::IoPlain(_) => "io",
            Error::Json(_) | Error::JsonFile { .. } => "json",
            Error::Http(_) | Error::HttpStatus { .. } => "network",
            Error::Zip(_) => "archive",
            Error::CurseForgeKeyMissing => "curseforgeKeyMissing",
            Error::CurseForgeApi { .. } => "curseforgeApi",
            Error::HytaleNotFound(_) => "hytaleNotFound",
            Error::OfficialLauncherNotFound => "officialLauncherNotFound",
            Error::OfficialLauncherRunning => "officialLauncherRunning",
            Error::GameRunning => "gameRunning",
            Error::InstanceNotFound(_) => "instanceNotFound",
            Error::ModNotFound(_) => "modNotFound",
            Error::ModRequired(_) => "modRequired",
            Error::InvalidPack(_) => "invalidPack",
            Error::UnsafePath(_) => "unsafePath",
            Error::HashMismatch { .. } => "hashMismatch",
            Error::Busy(_) => "busy",
            Error::Other(_) => "other",
        }
    }

    pub fn other(msg: impl Into<String>) -> Self {
        Error::Other(msg.into())
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Attach the offending path to `std::io` errors.
pub trait IoContext<T> {
    fn at(self, path: impl AsRef<Path>) -> Result<T>;
}

impl<T> IoContext<T> for std::io::Result<T> {
    fn at(self, path: impl AsRef<Path>) -> Result<T> {
        self.map_err(|source| Error::Io { path: path.as_ref().to_path_buf(), source })
    }
}
