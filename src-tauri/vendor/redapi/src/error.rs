//! 错误类型。业务层用 `?` 一路往上抛，UI 层 match 一下就能分类提示。

use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("url 解析失败: {0}")]
    Url(#[from] url::ParseError),

    #[error("http 请求失败: {0}")]
    Http(#[from] reqwest::Error),

    #[error("io 失败: {0}")]
    Io(#[from] std::io::Error),

    #[error("服务端返回 {status}: {body}")]
    Api { status: u16, body: String },

    #[error("响应解析失败: {0}")]
    Json(#[from] serde_json::Error),
}

impl Error {
    /// 上游 404，通常是 uid 拼错了
    pub fn is_not_found(&self) -> bool {
        matches!(self, Error::Api { status: 404, .. })
    }

    /// 可以重试的错误：网络层 / 429 / 5xx
    pub fn retryable(&self) -> bool {
        match self {
            Error::Http(e) => e.is_timeout() || e.is_connect() || e.is_request(),
            Error::Api { status, .. } => *status == 429 || *status >= 500,
            _ => false,
        }
    }
}
