//! Hash-verified downloads into a content-addressed cache shared by all instances.

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use sha1::{Digest, Sha1};
use sha2::Sha256;
use tokio::io::AsyncWriteExt;

use crate::error::{Error, IoContext, Result};
use crate::pack::Hashes;

#[derive(Debug, Clone)]
pub struct DownloadRequest {
    pub url: String,
    pub hashes: Hashes,
    pub size: Option<u64>,
    /// Human-readable name for errors and progress.
    pub label: String,
}

/// Build the shared HTTP client.
pub fn http_client(user_agent: &str) -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(user_agent)
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
        .build()?)
}

fn cache_path(cache_dir: &Path, algo: &str, hash: &str) -> PathBuf {
    let prefix = hash.get(..2).unwrap_or("xx");
    cache_dir.join(algo).join(prefix).join(hash)
}

/// The cache location for a file with these hashes, if any hash is known.
pub fn cached_file(cache_dir: &Path, hashes: &Hashes) -> Option<PathBuf> {
    let h = hashes.normalized();
    if let Some(s) = h.sha1.as_deref() {
        let p = cache_path(cache_dir, "sha1", s);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(s) = h.sha256.as_deref() {
        let p = cache_path(cache_dir, "sha256", s);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Download `req` into the cache (or reuse a cached copy) and return the cached file path.
/// `on_bytes` is called with the number of new bytes as they arrive.
pub async fn fetch_to_cache(
    http: &reqwest::Client,
    cache_dir: &Path,
    req: &DownloadRequest,
    on_bytes: &(dyn Fn(u64) + Send + Sync),
) -> Result<PathBuf> {
    if let Some(p) = cached_file(cache_dir, &req.hashes) {
        on_bytes(req.size.unwrap_or_else(|| std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0)));
        return Ok(p);
    }
    let mut last_err = None;
    for attempt in 0..3u32 {
        match try_download(http, cache_dir, req, on_bytes).await {
            Ok(p) => return Ok(p),
            // Permanent failures: don't hammer the server.
            Err(e @ Error::HttpStatus { status: 400..=499, .. }) => return Err(e),
            Err(e) => {
                tracing::warn!("download of {} failed (attempt {}): {e}", req.label, attempt + 1);
                last_err = Some(e);
                tokio::time::sleep(Duration::from_millis(600 * 2u64.pow(attempt))).await;
            }
        }
    }
    Err(last_err.unwrap_or_else(|| Error::other("download failed")))
}

async fn try_download(
    http: &reqwest::Client,
    cache_dir: &Path,
    req: &DownloadRequest,
    on_bytes: &(dyn Fn(u64) + Send + Sync),
) -> Result<PathBuf> {
    let expected = req.hashes.normalized();
    let resp = http.get(&req.url).send().await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(Error::HttpStatus { status: status.as_u16(), url: req.url.clone() });
    }
    let tmp_dir = cache_dir.join("tmp");
    tokio::fs::create_dir_all(&tmp_dir).await.at(&tmp_dir)?;
    let tmp = tmp_dir.join(uuid::Uuid::new_v4().simple().to_string());

    let result: Result<(String, String)> = async {
        let mut file = tokio::fs::File::create(&tmp).await.at(&tmp)?;
        let mut s1 = Sha1::new();
        let mut s256 = Sha256::new();
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            s1.update(&chunk);
            s256.update(&chunk);
            file.write_all(&chunk).await.at(&tmp)?;
            on_bytes(chunk.len() as u64);
        }
        file.flush().await.at(&tmp)?;
        file.sync_all().await.at(&tmp)?;
        Ok((hex::encode(s1.finalize()), hex::encode(s256.finalize())))
    }
    .await;

    let (sha1, sha256) = match result {
        Ok(h) => h,
        Err(e) => {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(e);
        }
    };
    let mismatch = |algo: &'static str, exp: &str, actual: &str| Error::HashMismatch {
        file: req.label.clone(),
        algo,
        expected: exp.to_string(),
        actual: actual.to_string(),
    };
    if let Some(exp) = expected.sha1.as_deref()
        && exp != sha1
    {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(mismatch("sha1", exp, &sha1));
    }
    if let Some(exp) = expected.sha256.as_deref()
        && exp != sha256
    {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(mismatch("sha256", exp, &sha256));
    }
    // Key by the hash the caller knows, so the next lookup finds it.
    let final_path = if expected.sha1.is_none() && expected.sha256.is_some() {
        cache_path(cache_dir, "sha256", &sha256)
    } else {
        cache_path(cache_dir, "sha1", &sha1)
    };
    if let Some(parent) = final_path.parent() {
        tokio::fs::create_dir_all(parent).await.at(parent)?;
    }
    if final_path.is_file() {
        let _ = tokio::fs::remove_file(&tmp).await;
    } else {
        tokio::fs::rename(&tmp, &final_path).await.at(&final_path)?;
    }
    Ok(final_path)
}

/// Download a URL to an exact path (pack archives). Verifies `sha256` when given.
pub async fn download_file(http: &reqwest::Client, url: &str, dest: &Path, sha256: Option<&str>) -> Result<()> {
    let resp = http.get(url).send().await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(Error::HttpStatus { status: status.as_u16(), url: url.to_string() });
    }
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent).await.at(parent)?;
    }
    let mut file = tokio::fs::File::create(dest).await.at(dest)?;
    let mut hasher = Sha256::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        hasher.update(&chunk);
        file.write_all(&chunk).await.at(dest)?;
    }
    file.flush().await.at(dest)?;
    drop(file);
    if let Some(exp) = sha256 {
        let actual = hex::encode(hasher.finalize());
        if !exp.eq_ignore_ascii_case(&actual) {
            let _ = tokio::fs::remove_file(dest).await;
            return Err(Error::HashMismatch {
                file: url.to_string(),
                algo: "sha256",
                expected: exp.to_ascii_lowercase(),
                actual,
            });
        }
    }
    Ok(())
}

/// Fetch a small JSON document.
pub async fn get_json<T: serde::de::DeserializeOwned>(http: &reqwest::Client, url: &str) -> Result<T> {
    let resp = http.get(url).send().await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(Error::HttpStatus { status: status.as_u16(), url: url.to_string() });
    }
    let bytes = resp.bytes().await?;
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    Ok(serde_json::from_slice(bytes)?)
}
