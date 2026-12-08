//! Small filesystem helpers: atomic writes, safe path joins, hashing, recursive copies.

use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde::de::DeserializeOwned;
use sha1::{Digest, Sha1};
use sha2::Sha256;

use crate::error::{Error, IoContext, Result};

/// Seconds since the Unix epoch.
pub fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Write `bytes` to `path` atomically: write a sibling temp file, flush it to disk, then rename over
/// the target. Readers never observe a half-written file, which matters for files the official
/// Hytale Launcher reads (`patchline.json`).
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().ok_or_else(|| Error::other(format!("{} has no parent directory", path.display())))?;
    fs::create_dir_all(dir).at(dir)?;
    let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
    let tmp = dir.join(format!(".{file_name}.{}.tmp", uuid::Uuid::new_v4().simple()));
    {
        let mut f = fs::File::create(&tmp).at(&tmp)?;
        f.write_all(bytes).at(&tmp)?;
        f.sync_all().at(&tmp)?;
    }
    // std::fs::rename replaces an existing destination on all supported platforms.
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(Error::Io { path: path.to_path_buf(), source: e });
    }
    Ok(())
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let bytes = fs::read(path).at(path)?;
    // Tolerate a UTF-8 BOM (Windows editors like to add one).
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    serde_json::from_slice(bytes).map_err(|source| Error::JsonFile { path: path.to_path_buf(), source })
}

pub fn write_json_pretty<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    atomic_write(path, &bytes)
}

/// Join a *relative*, forward-slash path from an untrusted source (pack manifest, zip entry) onto
/// `root`, refusing anything that could escape it (`..`, absolute paths, drive prefixes).
pub fn safe_join(root: &Path, rel: &str) -> Result<PathBuf> {
    let rel = rel.replace('\\', "/");
    if rel.is_empty() || rel.starts_with('/') {
        return Err(Error::UnsafePath(rel));
    }
    let mut out = root.to_path_buf();
    for comp in Path::new(&rel).components() {
        match comp {
            Component::Normal(part) => {
                let s = part.to_string_lossy();
                // Reject alternate data streams / drive-relative tricks on Windows.
                if s.contains(':') {
                    return Err(Error::UnsafePath(rel));
                }
                out.push(part);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(Error::UnsafePath(rel));
            }
        }
    }
    if out == root {
        return Err(Error::UnsafePath(rel));
    }
    Ok(out)
}

/// Reduce an arbitrary string to a safe single file name.
pub fn sanitize_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').to_string();
    if trimmed.is_empty() { "file".to_string() } else { trimmed }
}

/// Lowercase, dash-separated identifier derived from a display name.
pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "instance".to_string()
    } else {
        out.truncate(48);
        out
    }
}

pub struct FileHashes {
    pub sha1: String,
    pub sha256: String,
    pub size: u64,
}

pub fn hash_reader(mut r: impl Read) -> std::io::Result<FileHashes> {
    let mut s1 = Sha1::new();
    let mut s256 = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut size = 0u64;
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        s1.update(&buf[..n]);
        s256.update(&buf[..n]);
        size += n as u64;
    }
    Ok(FileHashes { sha1: hex::encode(s1.finalize()), sha256: hex::encode(s256.finalize()), size })
}

pub fn hash_file(path: &Path) -> Result<FileHashes> {
    let f = fs::File::open(path).at(path)?;
    hash_reader(std::io::BufReader::new(f)).at(path)
}

/// Move a file or directory, falling back to copy + delete across volumes.
pub fn move_path(from: &Path, to: &Path) -> Result<()> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).at(parent)?;
    }
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    if from.is_dir() {
        copy_dir_all(from, to)?;
        fs::remove_dir_all(from).at(from)?;
    } else {
        fs::copy(from, to).at(to)?;
        fs::remove_file(from).at(from)?;
    }
    Ok(())
}

/// Remove a file or a directory tree if it exists.
pub fn remove_path(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path).at(path),
        Ok(_) => fs::remove_file(path).at(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::Io { path: path.to_path_buf(), source: e }),
    }
}

pub fn copy_dir_all(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to).at(to)?;
    for entry in fs::read_dir(from).at(from)? {
        let entry = entry.at(from)?;
        let src = entry.path();
        let dst = to.join(entry.file_name());
        let ty = entry.file_type().at(&src)?;
        if ty.is_dir() {
            copy_dir_all(&src, &dst)?;
        } else if ty.is_file() {
            fs::copy(&src, &dst).at(&dst)?;
        }
        // Symlinks are skipped on purpose: packs must not smuggle links into an instance.
    }
    Ok(())
}

/// All regular files below `root`, as forward-slash relative paths, sorted.
pub fn list_files_relative(root: &Path) -> Result<Vec<String>> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) -> Result<()> {
        for entry in fs::read_dir(dir).at(dir)? {
            let entry = entry.at(dir)?;
            let path = entry.path();
            let ty = entry.file_type().at(&path)?;
            if ty.is_dir() {
                walk(base, &path, out)?;
            } else if ty.is_file()
                && let Ok(rel) = path.strip_prefix(base)
            {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    if root.is_dir() {
        walk(root, root, &mut out)?;
    }
    out.sort();
    Ok(out)
}

/// Total size in bytes of a file or directory tree (best effort).
pub fn path_size(path: &Path) -> u64 {
    match fs::metadata(path) {
        Ok(m) if m.is_file() => m.len(),
        Ok(m) if m.is_dir() => {
            fs::read_dir(path).map(|rd| rd.flatten().map(|e| path_size(&e.path())).sum()).unwrap_or(0)
        }
        _ => 0,
    }
}

/// Compare two paths loosely (case-insensitive on Windows, ignoring trailing separators).
pub fn same_path(a: &Path, b: &Path) -> bool {
    fn norm(p: &Path) -> String {
        let s = p.to_string_lossy().replace('\\', "/");
        let s = s.trim_end_matches('/').to_string();
        if cfg!(windows) { s.to_lowercase() } else { s }
    }
    norm(a) == norm(b)
}

/// True when `child` is inside (or equal to) `parent`, compared loosely like [`same_path`].
pub fn is_within(child: &Path, parent: &Path) -> bool {
    fn norm(p: &Path) -> String {
        let s = p.to_string_lossy().replace('\\', "/");
        let s = s.trim_end_matches('/').to_string();
        if cfg!(windows) { s.to_lowercase() } else { s }
    }
    let c = norm(child);
    let p = norm(parent);
    c == p || c.starts_with(&format!("{p}/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_join_rejects_escapes() {
        let root = Path::new("/tmp/root");
        assert!(safe_join(root, "../x").is_err());
        assert!(safe_join(root, "a/../../x").is_err());
        assert!(safe_join(root, "/etc/passwd").is_err());
        assert!(safe_join(root, "C:/Windows").is_err());
        assert!(safe_join(root, "a:stream").is_err());
        assert!(safe_join(root, "").is_err());
        assert_eq!(safe_join(root, "a/b.json").unwrap(), root.join("a").join("b.json"));
        assert_eq!(safe_join(root, "a\\b.json").unwrap(), root.join("a").join("b.json"));
    }

    #[test]
    fn slugify_names() {
        assert_eq!(slugify("Hytale: Infinite"), "hytale-infinite");
        assert_eq!(slugify("  My  Pack!! v2 "), "my-pack-v2");
        assert_eq!(slugify("???"), "instance");
    }

    #[test]
    fn sanitize_names() {
        assert_eq!(sanitize_file_name("../evil.jar"), "_evil.jar");
        assert_eq!(sanitize_file_name("a:b?.zip"), "a_b_.zip");
        assert_eq!(sanitize_file_name("..."), "file");
    }

    #[test]
    fn within_paths() {
        assert!(is_within(Path::new("/a/b/c"), Path::new("/a/b")));
        assert!(is_within(Path::new("/a/b"), Path::new("/a/b/")));
        assert!(!is_within(Path::new("/a/bc"), Path::new("/a/b")));
    }
}
