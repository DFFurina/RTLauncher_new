//! RedAPI 客户端。默认指向本地起的服务，也可以填远端地址。
//!
//! ```no_run
//! use redapi::Client;
//!
//! # async fn run() -> redapi::Result<()> {
//! let c = Client::new("http://127.0.0.1:8787")?;
//! let p = c.items(&ItemQuery::new().q("活塞门").limit(10)).await?;
//! for it in &p.items {
//!     println!("{} {}", it.uid(), it.title);
//!     c.download_to(&it.uid(), format!("./dl/{}.litematic", it.id)).await?;
//! }
//! # Ok(()) }
//! ```

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures::StreamExt;
use reqwest::header::{ACCEPT, USER_AGENT};
use reqwest::Url;
use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::error::{Error, Result};
use crate::models::{Category, Health, Item, Page, SourceInfo, SourceLoc, WikiArticle};

const UA: &str = "RedAPI-rs/1.0 (+https://github.com/DFFurina/RedAPI)";

/// 列表查询条件
#[derive(Debug, Clone, Default, Serialize)]
pub struct ItemQuery {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub q: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", rename = "format")]
    pub format: Option<String>,
    pub page: u32,
    pub limit: u32,
}

impl ItemQuery {
    pub fn new() -> Self {
        Self { page: 1, limit: 24, ..Default::default() }
    }
    pub fn source(mut self, v: impl Into<String>) -> Self {
        self.source = Some(v.into());
        self
    }
    pub fn q(mut self, v: impl Into<String>) -> Self {
        self.q = Some(v.into());
        self
    }
    pub fn category(mut self, v: impl Into<String>) -> Self {
        self.category = Some(v.into());
        self
    }
    /// latest / oldest / popular / least_popular / featured
    pub fn sort(mut self, v: impl Into<String>) -> Self {
        self.sort = Some(v.into());
        self
    }
    /// litematica / schematic / nbt ...
    pub fn format(mut self, v: impl Into<String>) -> Self {
        self.format = Some(v.into());
        self
    }
    pub fn page(mut self, v: u32) -> Self {
        self.page = v.max(1);
        self
    }
    pub fn limit(mut self, v: u32) -> Self {
        self.limit = v.clamp(1, 200);
        self
    }
}

/// wiki 查询
#[derive(Debug, Clone, Default, Serialize)]
pub struct WikiQuery {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub q: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    pub page: u32,
    pub limit: u32,
}

impl WikiQuery {
    pub fn new() -> Self {
        Self { page: 1, limit: 24, ..Default::default() }
    }
    pub fn q(mut self, v: impl Into<String>) -> Self {
        self.q = Some(v.into());
        self
    }
    pub fn category(mut self, v: impl Into<String>) -> Self {
        self.category = Some(v.into());
        self
    }
    pub fn page(mut self, v: u32) -> Self {
        self.page = v.max(1);
        self
    }
    pub fn limit(mut self, v: u32) -> Self {
        self.limit = v.clamp(1, 200);
        self
    }
}

/// 下载进度回调参数
#[derive(Debug, Clone, Copy)]
pub struct Progress {
    pub got: u64,
    pub total: Option<u64>,
}

impl Progress {
    /// 0.0 ~ 1.0，总长未知时给 0
    pub fn ratio(&self) -> f32 {
        match self.total {
            Some(t) if t > 0 => (self.got as f32 / t as f32).clamp(0.0, 1.0),
            _ => 0.0,
        }
    }
}

/// 客户端
#[derive(Debug, Clone)]
pub struct Client {
    base: Url,
    http: reqwest::Client,
    retries: u32,
}

impl Client {
    /// 默认 3 次重试、30s 超时
    pub fn new(base: impl AsRef<str>) -> Result<Self> {
        Self::builder(base).build()
    }

    pub fn builder(base: impl AsRef<str>) -> ClientBuilder {
        ClientBuilder {
            base: base.as_ref().trim_end_matches('/').to_string(),
            timeout: Duration::from_secs(30),
            retries: 3,
        }
    }

    /// 本地服务
    pub fn local() -> Result<Self> {
        Self::new("http://127.0.0.1:8787")
    }

    pub fn base_url(&self) -> &Url {
        &self.base
    }

    fn url(&self, path: &str) -> Result<Url> {
        Ok(self.base.join(path.trim_start_matches('/'))?)
    }

    async fn get_json<T: DeserializeOwned>(&self, url: Url) -> Result<T> {
        let mut last: Option<Error> = None;
        for i in 0..=self.retries {
            match self.http.get(url.clone()).send().await {
                Ok(r) => {
                    let status = r.status().as_u16();
                    if status == 200 {
                        let body = r.text().await?;
                        return Ok(serde_json::from_str(&body)?);
                    }
                    let body = r.text().await.unwrap_or_default();
                    let e = Error::Api { status, body };
                    if !e.retryable() || i == self.retries {
                        return Err(e);
                    }
                    last = Some(e);
                }
                Err(e) => {
                    let e = Error::Http(e);
                    if !e.retryable() || i == self.retries {
                        return Err(e);
                    }
                    last = Some(e);
                }
            }
            tokio::time::sleep(Duration::from_millis(400 * 2u64.pow(i))).await;
        }
        Err(last.unwrap_or(Error::Api { status: 0, body: "unknown".into() }))
    }

    /// 健康检查
    pub async fn health(&self) -> Result<Health> {
        self.get_json(self.url("/v1/health")?).await
    }

    /// 数据源列表
    pub async fn sources(&self) -> Result<Vec<SourceInfo>> {
        self.get_json(self.url("/v1/sources")?).await
    }

    /// 跨源或单源列表
    pub async fn items(&self, q: &ItemQuery) -> Result<Page<Item>> {
        let url = self.url("/v1/items")?;
        let mut req = self.http.get(url);
        let mut pairs: Vec<(String, String)> = vec![
            ("page".into(), q.page.to_string()),
            ("limit".into(), q.limit.to_string()),
        ];
        if let Some(v) = &q.source {
            pairs.push(("source".into(), v.clone()));
        }
        if let Some(v) = &q.q {
            pairs.push(("q".into(), v.clone()));
        }
        if let Some(v) = &q.category {
            pairs.push(("category".into(), v.clone()));
        }
        if let Some(v) = &q.sort {
            pairs.push(("sort".into(), v.clone()));
        }
        if let Some(v) = &q.format {
            pairs.push(("format".into(), v.clone()));
        }
        req = req.query(&pairs);
        let r = req.send().await?;
        let status = r.status().as_u16();
        let body = r.text().await?;
        if status != 200 {
            return Err(Error::Api { status, body });
        }
        Ok(serde_json::from_str(&body)?)
    }

    /// 条目详情。uid 支持 "source:id" 或裸 id
    pub async fn item(&self, uid: &str) -> Result<Item> {
        self.get_json(self.url(&format!("/v1/items/{}", enc(uid)))?).await
    }

    /// 分类，source 为 None 时合并全部
    pub async fn categories(&self, source: Option<&str>) -> Result<Vec<Category>> {
        let mut url = self.url("/v1/categories")?;
        if let Some(s) = source {
            url.query_pairs_mut().append_pair("source", s);
        }
        self.get_json(url).await
    }

    /// wiki 列表
    pub async fn wiki_articles(&self, q: &WikiQuery) -> Result<Page<WikiArticle>> {
        let mut url = self.url("/v1/wiki/articles")?;
        {
            let mut p = url.query_pairs_mut();
            p.append_pair("page", &q.page.to_string());
            p.append_pair("limit", &q.limit.to_string());
            if let Some(v) = &q.q {
                p.append_pair("q", v);
            }
            if let Some(v) = &q.category {
                p.append_pair("category", v);
            }
        }
        self.get_json(url).await
    }

    /// wiki 详情
    pub async fn wiki_article(&self, id: &str) -> Result<WikiArticle> {
        self.get_json(self.url(&format!("/v1/wiki/articles/{}", enc(id)))?).await
    }

    /// 拉原始字节，小文件够用
    pub async fn download_bytes(&self, uid: &str) -> Result<Vec<u8>> {
        let url = self.url(&format!("/v1/items/{}/download", enc(uid)))?;
        let r = self.http.get(url).send().await?;
        let status = r.status().as_u16();
        if status != 200 {
            let body = r.text().await.unwrap_or_default();
            return Err(Error::Api { status, body });
        }
        Ok(r.bytes().await?.to_vec())
    }

    /// 流式下载到磁盘，目录不存在会自动建
    pub async fn download_to(&self, uid: &str, path: impl AsRef<Path>) -> Result<u64> {
        self.download_with_progress(uid, path, |_| {}).await
    }

    /// 带进度回调的流式下载
    pub async fn download_with_progress<F>(
        &self,
        uid: &str,
        path: impl AsRef<Path>,
        mut cb: F,
    ) -> Result<u64>
    where
        F: FnMut(Progress),
    {
        let url = self.url(&format!("/v1/items/{}/download", enc(uid)))?;
        let r = self.http.get(url).send().await?;
        let status = r.status().as_u16();
        if status != 200 {
            let body = r.text().await.unwrap_or_default();
            return Err(Error::Api { status, body });
        }
        let total = r.content_length();
        let path = path.as_ref();
        if let Some(dir) = path.parent() {
            if !dir.as_os_str().is_empty() {
                tokio::fs::create_dir_all(dir).await?;
            }
        }
        let mut file = tokio::fs::File::create(path).await?;
        let mut got: u64 = 0;
        let mut stream = r.bytes_stream();
        cb(Progress { got, total });
        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            tokio::io::AsyncWriteExt::write_all(&mut file, &chunk).await?;
            got += chunk.len() as u64;
            cb(Progress { got, total });
        }
        tokio::io::AsyncWriteExt::flush(&mut file).await?;
        Ok(got)
    }

    /// 预览图
    pub async fn preview_bytes(&self, uid: &str, index: usize) -> Result<Vec<u8>> {
        let url = self.url(&format!("/v1/items/{}/preview?index={}", enc(uid), index))?;
        let r = self.http.get(url).send().await?;
        let status = r.status().as_u16();
        if status != 200 {
            let body = r.text().await.unwrap_or_default();
            return Err(Error::Api { status, body });
        }
        Ok(r.bytes().await?.to_vec())
    }

    /// 内容原始位置。`needs_browser()` 为真时说明在网盘上，得 open 浏览器
    pub async fn source(&self, uid: &str) -> Result<SourceLoc> {
        self.get_json(self.url(&format!("/v1/items/{}/source", enc(uid)))?).await
    }

    /// 批量下载，失败不中断，返回 (成功, 失败列表)
    pub async fn download_many(
        &self,
        uids: &[String],
        dir: impl AsRef<Path>,
    ) -> (Vec<PathBuf>, Vec<(String, String)>) {
        let dir = dir.as_ref().to_path_buf();
        let mut ok = Vec::new();
        let mut bad = Vec::new();
        for uid in uids {
            let name = uid.replace(':', "_").replace('/', "_");
            let p = dir.join(format!("{}.litematic", name));
            match self.download_to(uid, &p).await {
                Ok(_) => ok.push(p),
                Err(e) => bad.push((uid.clone(), e.to_string())),
            }
        }
        (ok, bad)
    }
}

/// 路径编码，避免 uid 里的特殊字符把 URL 拆坏
fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b':' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// 构造器
pub struct ClientBuilder {
    base: String,
    timeout: Duration,
    retries: u32,
}

impl ClientBuilder {
    pub fn timeout(mut self, d: Duration) -> Self {
        self.timeout = d;
        self
    }

    pub fn retries(mut self, n: u32) -> Self {
        self.retries = n.min(8);
        self
    }

    pub fn build(self) -> Result<Client> {
        let base = Url::parse(&format!("{}/", self.base))?;
        let http = reqwest::Client::builder()
            .user_agent(UA)
            .timeout(self.timeout)
            .pool_idle_timeout(Duration::from_secs(90))
            .default_headers({
                let mut h = reqwest::header::HeaderMap::new();
                h.insert(ACCEPT, "application/json".parse().unwrap());
                h.insert(USER_AGENT, UA.parse().unwrap());
                h
            })
            .build()?;
        Ok(Client { base, http, retries: self.retries })
    }
}
