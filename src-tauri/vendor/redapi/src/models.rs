//! 数据模型，和 RedAPI 的 JSON 一一对应。字段全部 Option，缺就 None，不 panic。

use serde::{Deserialize, Serialize};

/// 统计数
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Stats {
    #[serde(default)]
    pub views: Option<i64>,
    #[serde(default)]
    pub downloads: Option<i64>,
    #[serde(default)]
    pub likes: Option<i64>,
    #[serde(default)]
    pub favourites: Option<i64>,
}

/// 投影尺寸
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Dim {
    #[serde(default)]
    pub x: Option<i64>,
    #[serde(default)]
    pub y: Option<i64>,
    #[serde(default)]
    pub z: Option<i64>,
}

impl Dim {
    /// (x, y, z) 全齐才算有效
    pub fn is_valid(&self) -> bool {
        self.x.is_some() && self.y.is_some() && self.z.is_some()
    }

    /// 体积，用于排序
    pub fn volume(&self) -> i64 {
        match (self.x, self.y, self.z) {
            (Some(x), Some(y), Some(z)) => x.saturating_mul(y).saturating_mul(z),
            _ => 0,
        }
    }
}

/// 统一投影条目
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    #[serde(default)]
    pub uid: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub category_id: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub preview_urls: Vec<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub author_url: Option<String>,
    #[serde(default)]
    pub page_url: Option<String>,
    #[serde(default)]
    pub download_url: Option<String>,
    #[serde(default)]
    pub file_format: Option<String>,
    #[serde(default)]
    pub file_size: Option<i64>,
    #[serde(default)]
    pub dim: Option<Dim>,
    #[serde(default)]
    pub block_count: Option<i64>,
    #[serde(default)]
    pub game_version: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub stats: Stats,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub extra: serde_json::Value,
}

impl Item {
    /// source:id
    pub fn ensure_uid(&mut self) -> &str {
        if self.uid.is_empty() {
            self.uid = format!("{}:{}", self.source, self.id);
        }
        &self.uid
    }

    /// 无 uid 时现场拼一个
    pub fn uid(&self) -> String {
        if self.uid.is_empty() {
            format!("{}:{}", self.source, self.id)
        } else {
            self.uid.clone()
        }
    }
}

/// 分页结果
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Page<T> {
    #[serde(default)]
    pub items: Vec<T>,
    #[serde(default)]
    pub total: Option<i64>,
    #[serde(default)]
    pub page: i64,
    #[serde(default)]
    pub limit: i64,
    #[serde(default)]
    pub has_more: bool,
    #[serde(default)]
    pub source: Option<String>,
}

/// 分类
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Category {
    pub id: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub count: Option<i64>,
    #[serde(default)]
    pub cover_url: Option<String>,
}

/// 数据源信息
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SourceInfo {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// wiki 条目
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WikiArticle {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub extra: serde_json::Value,
}

/// 条目内容的原始位置。kind=file 能直接 GET，kind=pan 是网盘分享页
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SourceLoc {
    #[serde(default)]
    pub uid: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub url: String,
}

impl SourceLoc {
    /// 需要人去浏览器里点，不能直接下载
    pub fn needs_browser(&self) -> bool {
        self.kind != "file"
    }
}

/// 健康检查
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Health {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub sources: i64,
    #[serde(default)]
    pub ids: Vec<String>,
}
