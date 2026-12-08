//! News feeds shown as cards on the launcher's home screen.
//!
//! Format (see docs/PACK_FORMAT.md#news-feed): `{"items": [{"title", "summary", "image", "url", "date"}]}`
//! or a bare array of items. Relative `image`/`url` values resolve against the feed URL.

use serde::{Deserialize, Serialize};

use crate::download::get_json;
use crate::error::Result;
use crate::pack::is_url;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewsItem {
    pub title: String,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub date: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Feed {
    Wrapped { items: Vec<NewsItem> },
    Bare(Vec<NewsItem>),
}

pub const MAX_ITEMS: usize = 12;

pub async fn fetch_news(http: &reqwest::Client, feed_url: &str) -> Result<Vec<NewsItem>> {
    let feed: Feed = get_json(http, feed_url).await?;
    let mut items = match feed {
        Feed::Wrapped { items } | Feed::Bare(items) => items,
    };
    let base = url::Url::parse(feed_url).ok();
    for item in &mut items {
        for field in [&mut item.image, &mut item.url] {
            if let (Some(v), Some(base)) = (field.as_mut(), base.as_ref())
                && !is_url(v)
                && let Ok(abs) = base.join(v)
            {
                *v = abs.to_string();
            }
            // Only web links leave the launcher.
            if field.as_deref().is_some_and(|v| !v.starts_with("https://") && !v.starts_with("http://")) {
                *field = None;
            }
        }
    }
    items.retain(|i| !i.title.trim().is_empty());
    items.truncate(MAX_ITEMS);
    Ok(items)
}
