//! CurseForge API client (https://docs.curseforge.com/rest-api/), scoped to Hytale.
//!
//! An API key is required (free, from https://console.curseforge.com). Mods whose authors opted
//! out of third-party distribution return no `downloadUrl`; those must be downloaded manually by
//! the player from the CurseForge website. We never work around that.

use std::collections::HashMap;

use serde::de::{DeserializeOwned, Deserializer};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{Error, Result};

pub const API_BASE: &str = "https://api.curseforge.com";
/// CurseForge game id for Hytale.
pub const HYTALE_GAME_ID: u64 = 70216;
/// CurseForge class id for Hytale "Mods". TODO: confirm with `GET /v1/categories?gameId=70216&classesOnly=true`.
pub const HYTALE_MODS_CLASS_ID: u64 = 9137;
/// Max page size the API accepts.
pub const MAX_PAGE_SIZE: u32 = 50;

/// `null` → `Default::default()`.
fn null_default<'de, D, T>(d: D) -> std::result::Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfLinks {
    #[serde(default)]
    pub website_url: Option<String>,
    #[serde(default)]
    pub wiki_url: Option<String>,
    #[serde(default)]
    pub issues_url: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfAsset {
    #[serde(default)]
    pub thumbnail_url: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfAuthor {
    #[serde(default)]
    pub id: u64,
    #[serde(default, deserialize_with = "null_default")]
    pub name: String,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfCategory {
    pub id: u64,
    #[serde(default, deserialize_with = "null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub slug: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub class_id: Option<u64>,
    #[serde(default)]
    pub parent_category_id: Option<u64>,
    #[serde(default)]
    pub is_class: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfHash {
    #[serde(default, deserialize_with = "null_default")]
    pub value: String,
    /// 1 = SHA-1, 2 = MD5.
    #[serde(default)]
    pub algo: u8,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfDependency {
    pub mod_id: u64,
    /// 1 embedded, 2 optional, 3 required, 4 tool, 5 incompatible, 6 include.
    #[serde(default)]
    pub relation_type: u8,
}

pub const RELATION_REQUIRED: u8 = 3;
pub const RELEASE_TYPE_RELEASE: u8 = 1;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfFile {
    pub id: u64,
    #[serde(default)]
    pub mod_id: u64,
    #[serde(default, deserialize_with = "null_default")]
    pub display_name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub file_name: String,
    /// 1 release, 2 beta, 3 alpha.
    #[serde(default)]
    pub release_type: u8,
    #[serde(default)]
    pub file_date: Option<String>,
    #[serde(default)]
    pub file_length: u64,
    #[serde(default)]
    pub download_count: f64,
    /// `None` when the author disallows third-party distribution.
    #[serde(default)]
    pub download_url: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub hashes: Vec<CfHash>,
    #[serde(default, deserialize_with = "null_default")]
    pub game_versions: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub dependencies: Vec<CfDependency>,
    #[serde(default)]
    pub is_available: Option<bool>,
}

impl CfFile {
    pub fn sha1(&self) -> Option<String> {
        self.hashes.iter().find(|h| h.algo == 1 && h.value.len() == 40).map(|h| h.value.to_ascii_lowercase())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfMod {
    pub id: u64,
    #[serde(default)]
    pub game_id: u64,
    #[serde(default, deserialize_with = "null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub slug: String,
    #[serde(default, deserialize_with = "null_default")]
    pub summary: String,
    #[serde(default)]
    pub download_count: f64,
    #[serde(default)]
    pub thumbs_up_count: Option<f64>,
    #[serde(default, deserialize_with = "null_default")]
    pub links: CfLinks,
    #[serde(default)]
    pub logo: Option<CfAsset>,
    #[serde(default, deserialize_with = "null_default")]
    pub authors: Vec<CfAuthor>,
    #[serde(default, deserialize_with = "null_default")]
    pub categories: Vec<CfCategory>,
    #[serde(default, deserialize_with = "null_default")]
    pub latest_files: Vec<CfFile>,
    #[serde(default)]
    pub main_file_id: Option<u64>,
    #[serde(default)]
    pub class_id: Option<u64>,
    #[serde(default)]
    pub date_modified: Option<String>,
    #[serde(default)]
    pub date_released: Option<String>,
    #[serde(default)]
    pub allow_mod_distribution: Option<bool>,
    #[serde(default)]
    pub is_available: Option<bool>,
}

impl CfMod {
    pub fn icon_url(&self) -> Option<String> {
        self.logo.as_ref().and_then(|l| l.thumbnail_url.clone().or_else(|| l.url.clone()))
    }
    pub fn author_names(&self) -> Vec<String> {
        self.authors.iter().map(|a| a.name.clone()).filter(|n| !n.is_empty()).collect()
    }
    /// The CurseForge web page for this mod.
    pub fn page_url(&self) -> String {
        self.links
            .website_url
            .clone()
            .filter(|u| !u.is_empty())
            .unwrap_or_else(|| format!("https://www.curseforge.com/hytale/mods/{}", self.slug))
    }
    /// The CurseForge web page for one file (where manual downloads happen).
    pub fn file_page_url(&self, file_id: u64) -> String {
        format!("{}/files/{file_id}", self.page_url().trim_end_matches('/'))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfPagination {
    #[serde(default)]
    pub index: u32,
    #[serde(default)]
    pub page_size: u32,
    #[serde(default)]
    pub result_count: u32,
    #[serde(default)]
    pub total_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchPage {
    pub data: Vec<CfMod>,
    #[serde(default)]
    pub pagination: CfPagination,
}

#[derive(Deserialize)]
struct Envelope<T> {
    data: T,
}

/// `sortField` values accepted by `/v1/mods/search`.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SortField {
    Featured,
    #[default]
    Popularity,
    LastUpdated,
    Name,
    TotalDownloads,
    ReleasedDate,
}

impl SortField {
    fn api_value(self) -> u8 {
        match self {
            SortField::Featured => 1,
            SortField::Popularity => 2,
            SortField::LastUpdated => 3,
            SortField::Name => 4,
            SortField::TotalDownloads => 6,
            SortField::ReleasedDate => 11,
        }
    }
    fn default_order(self) -> &'static str {
        if self == SortField::Name { "asc" } else { "desc" }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchParams {
    pub query: String,
    pub category_id: Option<u64>,
    pub class_id: Option<u64>,
    pub sort: SortField,
    pub index: u32,
    pub page_size: u32,
}

#[derive(Clone)]
pub struct CurseForge {
    http: reqwest::Client,
    key: String,
    base: String,
}

impl CurseForge {
    pub fn new(http: reqwest::Client, key: impl Into<String>) -> Self {
        Self { http, key: key.into(), base: API_BASE.to_string() }
    }

    /// Point at a different server (tests, proxies).
    pub fn with_base(mut self, base: impl Into<String>) -> Self {
        self.base = base.into();
        self
    }

    async fn send<T: DeserializeOwned>(&self, req: reqwest::RequestBuilder) -> Result<T> {
        let resp =
            req.header("x-api-key", &self.key).header(reqwest::header::ACCEPT, "application/json").send().await?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            let api_message = serde_json::from_str::<Value>(&body).ok().and_then(|v| {
                v.get("errorMessage").or_else(|| v.get("message")).and_then(Value::as_str).map(str::to_string)
            });
            let message = api_message.unwrap_or_else(|| match status.as_u16() {
                401 | 403 => "the API key was rejected. Check it in Settings.".into(),
                404 => "not found".into(),
                429 => "rate limited, try again in a moment".into(),
                _ => body.chars().take(200).collect(),
            });
            return Err(Error::CurseForgeApi { status: status.as_u16(), message });
        }
        Ok(resp.json::<T>().await?)
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base.trim_end_matches('/'), path)
    }

    /// Search Hytale mods.
    pub async fn search(&self, params: &SearchParams) -> Result<SearchPage> {
        let page_size = if params.page_size == 0 { 20 } else { params.page_size.min(MAX_PAGE_SIZE) };
        let mut query: Vec<(&str, String)> = vec![
            ("gameId", HYTALE_GAME_ID.to_string()),
            ("classId", params.class_id.unwrap_or(HYTALE_MODS_CLASS_ID).to_string()),
            ("sortField", params.sort.api_value().to_string()),
            ("sortOrder", params.sort.default_order().to_string()),
            ("index", params.index.to_string()),
            ("pageSize", page_size.to_string()),
        ];
        let q = params.query.trim();
        if !q.is_empty() {
            query.push(("searchFilter", q.to_string()));
        }
        if let Some(c) = params.category_id {
            query.push(("categoryId", c.to_string()));
        }
        self.send(self.http.get(self.url("/v1/mods/search")).query(&query)).await
    }

    pub async fn mod_info(&self, mod_id: u64) -> Result<CfMod> {
        let env: Envelope<CfMod> = self.send(self.http.get(self.url(&format!("/v1/mods/{mod_id}")))).await?;
        Ok(env.data)
    }

    /// Batch lookup of mods by id.
    pub async fn mods(&self, mod_ids: &[u64]) -> Result<Vec<CfMod>> {
        if mod_ids.is_empty() {
            return Ok(Vec::new());
        }
        let body = serde_json::json!({ "modIds": mod_ids, "filterPcOnly": true });
        let env: Envelope<Vec<CfMod>> = self.send(self.http.post(self.url("/v1/mods")).json(&body)).await?;
        Ok(env.data)
    }

    /// Batch lookup of files by id.
    pub async fn files(&self, file_ids: &[u64]) -> Result<Vec<CfFile>> {
        if file_ids.is_empty() {
            return Ok(Vec::new());
        }
        let body = serde_json::json!({ "fileIds": file_ids });
        let env: Envelope<Vec<CfFile>> = self.send(self.http.post(self.url("/v1/mods/files")).json(&body)).await?;
        Ok(env.data)
    }

    pub async fn file(&self, mod_id: u64, file_id: u64) -> Result<CfFile> {
        let env: Envelope<CfFile> =
            self.send(self.http.get(self.url(&format!("/v1/mods/{mod_id}/files/{file_id}")))).await?;
        Ok(env.data)
    }

    /// Files of a mod, newest first.
    pub async fn mod_files(&self, mod_id: u64, index: u32, page_size: u32) -> Result<Vec<CfFile>> {
        let query = [("index", index.to_string()), ("pageSize", page_size.clamp(1, MAX_PAGE_SIZE).to_string())];
        let env: Envelope<Vec<CfFile>> =
            self.send(self.http.get(self.url(&format!("/v1/mods/{mod_id}/files"))).query(&query)).await?;
        let mut files = env.data;
        files.sort_by(|a, b| b.file_date.cmp(&a.file_date));
        Ok(files)
    }

    /// Categories for Hytale mods.
    pub async fn categories(&self) -> Result<Vec<CfCategory>> {
        let query = [("gameId", HYTALE_GAME_ID.to_string()), ("classId", HYTALE_MODS_CLASS_ID.to_string())];
        let env: Envelope<Vec<CfCategory>> = self.send(self.http.get(self.url("/v1/categories")).query(&query)).await?;
        let mut cats: Vec<CfCategory> = env.data.into_iter().filter(|c| c.is_class != Some(true)).collect();
        cats.sort_by_key(|a| a.name.to_lowercase());
        Ok(cats)
    }

    /// The newest usable file of a mod (releases preferred unless `include_prerelease`).
    pub async fn latest_file(&self, mod_id: u64, include_prerelease: bool) -> Result<Option<CfFile>> {
        let files = self.mod_files(mod_id, 0, MAX_PAGE_SIZE).await?;
        Ok(pick_latest(files, include_prerelease))
    }

    /// Batch helpers that index results by id.
    pub async fn files_by_id(&self, file_ids: &[u64]) -> Result<HashMap<u64, CfFile>> {
        Ok(self.files(file_ids).await?.into_iter().map(|f| (f.id, f)).collect())
    }
    pub async fn mods_by_id(&self, mod_ids: &[u64]) -> Result<HashMap<u64, CfMod>> {
        Ok(self.mods(mod_ids).await?.into_iter().map(|m| (m.id, m)).collect())
    }
}

/// Newest available file; releases first unless prereleases are allowed (falls back to any file).
pub fn pick_latest(mut files: Vec<CfFile>, include_prerelease: bool) -> Option<CfFile> {
    files.retain(|f| f.is_available != Some(false));
    files.sort_by(|a, b| b.file_date.cmp(&a.file_date));
    if !include_prerelease && let Some(pos) = files.iter().position(|f| f.release_type == RELEASE_TYPE_RELEASE) {
        return Some(files.swap_remove(pos));
    }
    files.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_search_response_with_nulls() {
        let json = r#"{
          "data": [{
            "id": 123, "gameId": 70216, "name": "Cool Mod", "slug": "cool-mod",
            "summary": null, "downloadCount": 1234.0,
            "links": null,
            "logo": {"thumbnailUrl": "https://media.forgecdn.net/x.png", "url": null},
            "authors": [{"id": 1, "name": "Ada", "url": null}],
            "categories": null,
            "latestFiles": [{"id": 9, "modId": 123, "displayName": "Cool 1.0", "fileName": "cool-1.0.jar",
              "releaseType": 1, "fileDate": "2026-11-01T00:00:00Z", "fileLength": 10,
              "downloadUrl": null, "hashes": [{"value": "DA39A3EE5E6B4B0D3255BFEF95601890AFD80709", "algo": 1}],
              "gameVersions": ["1.0"], "dependencies": [{"modId": 5, "relationType": 3}]}],
            "allowModDistribution": false
          }],
          "pagination": {"index": 0, "pageSize": 20, "resultCount": 1, "totalCount": 1}
        }"#;
        let page: SearchPage = serde_json::from_str(json).unwrap();
        let m = &page.data[0];
        assert_eq!(m.summary, "");
        assert_eq!(m.icon_url().as_deref(), Some("https://media.forgecdn.net/x.png"));
        assert_eq!(m.page_url(), "https://www.curseforge.com/hytale/mods/cool-mod");
        let f = &m.latest_files[0];
        assert_eq!(f.sha1().as_deref(), Some("da39a3ee5e6b4b0d3255bfef95601890afd80709"));
        assert!(f.download_url.is_none());
        assert_eq!(f.dependencies[0].relation_type, RELATION_REQUIRED);
    }

    #[test]
    fn picks_latest_release() {
        let f =
            |id, rt, date: &str| CfFile { id, release_type: rt, file_date: Some(date.into()), ..Default::default() };
        let files = vec![f(1, 1, "2026-01-01"), f(2, 2, "2026-03-01"), f(3, 1, "2026-02-01")];
        assert_eq!(pick_latest(files.clone(), false).unwrap().id, 3);
        assert_eq!(pick_latest(files, true).unwrap().id, 2);
        assert_eq!(pick_latest(vec![f(7, 3, "2026-01-01")], false).unwrap().id, 7);
    }
}
