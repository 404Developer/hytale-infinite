//! Progress reporting for long-running tasks (pack installs, downloads).

use serde::Serialize;

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProgressUpdate {
    /// Task identifier, e.g. `install:<instance id>`.
    pub task: String,
    /// `resolving`, `downloading`, `installing`, `done` or `failed`.
    pub stage: String,
    pub message: String,
    /// Files processed / total files.
    pub done: u64,
    pub total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

pub trait Progress: Send + Sync {
    fn report(&self, update: ProgressUpdate);
}

/// Discards all updates.
pub struct NoProgress;

impl Progress for NoProgress {
    fn report(&self, _update: ProgressUpdate) {}
}

impl<F: Fn(ProgressUpdate) + Send + Sync> Progress for F {
    fn report(&self, update: ProgressUpdate) {
        self(update)
    }
}
