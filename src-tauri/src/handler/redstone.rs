//! 投影站接入（RedAPI）。
//!
//! 七个投影站统一成一套接口，客户端 crate 在 `vendor/redapi`。
//! 地址默认指本机 8787，服务没起的时候前端会拿到连接错误。

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use redapi::{Category, Client, Health, Item, ItemQuery, Page, SourceInfo, SourceLoc, WikiArticle, WikiQuery};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

const DEFAULT_BASE_URL: &str = "http://127.0.0.1:8787";

static TASK_COUNTER: AtomicU64 = AtomicU64::new(1);

/// 建客户端。baseUrl 为空时用本机默认地址
fn make_client(baseUrl: Option<String>) -> Result<Client, String> {
    let base = baseUrl
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_BASE_URL.to_string());
    // 跨源搜索要等服务端把 7 个站抓完，实测冷启动 7s 左右，30s 留足余量
    Client::builder(base)
        .timeout(Duration::from_secs(30))
        .retries(1)
        .build()
        .map_err(|e| format!("bad base url: {e}"))
}

/// 下载进度
#[derive(Clone, Serialize)]
struct ProgressPayload {
    task_id: u64,
    percent: f64,
}

/// 下载结束
#[derive(Clone, Serialize)]
struct FinishedPayload {
    task_id: u64,
    path: String,
    error: Option<String>,
}

/// 服务是否在线，顺便带回版本和来源数
#[tauri::command]
pub async fn redapi_health(baseUrl: Option<String>) -> Result<Health, String> {
    let c = make_client(baseUrl)?;
    c.health().await.map_err(|e| e.to_string())
}

/// 支持的站点列表
#[tauri::command]
pub async fn redapi_sources(baseUrl: Option<String>) -> Result<Vec<SourceInfo>, String> {
    let c = make_client(baseUrl)?;
    c.sources().await.map_err(|e| e.to_string())
}

/// 分类，source 为空时合并全部站点
#[tauri::command]
pub async fn redapi_categories(
    baseUrl: Option<String>,
    source: Option<String>,
) -> Result<Vec<Category>, String> {
    let c = make_client(baseUrl)?;
    c.categories(source.as_deref())
        .await
        .map_err(|e| e.to_string())
}

/// 列表和搜索。q 为空就是浏览
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn redapi_search(
    baseUrl: Option<String>,
    q: Option<String>,
    source: Option<String>,
    category: Option<String>,
    sort: Option<String>,
    format: Option<String>,
    page: Option<u32>,
    limit: Option<u32>,
) -> Result<Page<Item>, String> {
    let c = make_client(baseUrl)?;
    let mut query = ItemQuery::new()
        .page(page.unwrap_or(1))
        .limit(limit.unwrap_or(24));
    if let Some(v) = q.filter(|v| !v.trim().is_empty()) {
        query = query.q(v);
    }
    if let Some(v) = source.filter(|v| !v.trim().is_empty()) {
        query = query.source(v);
    }
    if let Some(v) = category.filter(|v| !v.trim().is_empty()) {
        query = query.category(v);
    }
    if let Some(v) = sort.filter(|v| !v.trim().is_empty()) {
        query = query.sort(v);
    }
    if let Some(v) = format.filter(|v| !v.trim().is_empty()) {
        query = query.format(v);
    }
    c.items(&query).await.map_err(|e| e.to_string())
}

/// 条目详情
#[tauri::command]
pub async fn redapi_item(baseUrl: Option<String>, uid: String) -> Result<Item, String> {
    let c = make_client(baseUrl)?;
    c.item(&uid).await.map_err(|e| e.to_string())
}

/// 预览图，转成 data URL 直接给 <img>
#[tauri::command]
pub async fn redapi_preview(
    baseUrl: Option<String>,
    uid: String,
    index: Option<usize>,
) -> Result<String, String> {
    let c = make_client(baseUrl)?;
    let bytes = c
        .preview_bytes(&uid, index.unwrap_or(0))
        .await
        .map_err(|e| e.to_string())?;
    let mime = match bytes.get(..4) {
        Some([0x89, b'P', b'N', b'G']) => "image/png",
        Some([b'R', b'I', b'F', b'F']) => "image/webp",
        _ => "image/jpeg",
    };
    Ok(format!("data:{};base64,{}", mime, BASE64.encode(bytes)))
}

/// 文件原始位置。needs_browser 为真说明在网盘上，得用浏览器打开
#[tauri::command]
pub async fn redapi_source_info(
    baseUrl: Option<String>,
    uid: String,
) -> Result<SourceLoc, String> {
    let c = make_client(baseUrl)?;
    c.source(&uid).await.map_err(|e| e.to_string())
}

/// wiki（刻萌百科）文章列表
#[tauri::command]
pub async fn redapi_wiki(
    baseUrl: Option<String>,
    q: Option<String>,
    category: Option<String>,
    page: Option<u32>,
    limit: Option<u32>,
) -> Result<Page<WikiArticle>, String> {
    let c = make_client(baseUrl)?;
    let mut query = WikiQuery::new()
        .page(page.unwrap_or(1))
        .limit(limit.unwrap_or(20));
    if let Some(v) = q.filter(|v| !v.trim().is_empty()) {
        query = query.q(v);
    }
    if let Some(v) = category.filter(|v| !v.trim().is_empty()) {
        query = query.category(v);
    }
    c.wiki_articles(&query).await.map_err(|e| e.to_string())
}

/// wiki 文章详情
#[tauri::command]
pub async fn redapi_wiki_article(
    baseUrl: Option<String>,
    id: String,
) -> Result<WikiArticle, String> {
    let c = make_client(baseUrl)?;
    c.wiki_article(&id).await.map_err(|e| e.to_string())
}

/// 下载到指定目录，返回 taskId；进度走 redapi-download-progress / -finished
#[tauri::command]
pub async fn redapi_download(
    app: AppHandle,
    baseUrl: Option<String>,
    uid: String,
    saveDir: String,
    fileName: Option<String>,
) -> Result<u64, String> {
    let c = make_client(baseUrl)?;
    let task_id = TASK_COUNTER.fetch_add(1, Ordering::SeqCst);
    let fallback = format!("{}.litematic", uid.replace([':', '/'], "_"));
    let name = sanitize_name(
        fileName
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&fallback),
    );
    let path = PathBuf::from(&saveDir).join(&name);
    let path_str = path.to_string_lossy().to_string();

    tokio::spawn(async move {
        let cb_app = app.clone();
        let result = c
            .download_with_progress(&uid, &path, move |p| {
                let _ = cb_app.emit(
                    "redapi-download-progress",
                    ProgressPayload {
                        task_id,
                        percent: (p.ratio() * 100.0) as f64,
                    },
                );
            })
            .await;
        let _ = app.emit(
            "redapi-download-finished",
            FinishedPayload {
                task_id,
                path: path_str,
                error: result.err().map(|e| e.to_string()),
            },
        );
    });

    Ok(task_id)
}

/// 服务已经在跑就不用管
async fn service_alive(base: &str) -> bool {
    let Ok(c) = make_client(Some(base.to_string())) else {
        return false;
    };
    matches!(
        tokio::time::timeout(Duration::from_secs(2), c.health()).await,
        Ok(Ok(_))
    )
}

/// 内嵌的 redapi.exe（build.rs 生成；没放文件时是空占位）
static EMBEDDED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/redapi_embed.bin"));

/// 用户级数据目录，放解出来的服务。REDAPI_HOME 可覆盖（便携/测试用）
fn data_dir() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("REDAPI_HOME") {
        if !p.is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(|p| PathBuf::from(p).join("com.lighting-team.rtlauncher"))
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local").join("share").join("rtlauncher"))
    }
}

/// 解出内嵌的服务，返回可执行文件路径；没内嵌就返回 None
fn ensure_embedded(force: bool) -> Option<PathBuf> {
    if EMBEDDED.is_empty() {
        return None;
    }
    // 放启动器的数据目录，避免每次启动都解一遍
    let dir = data_dir()?.join("redapi");
    let exe = dir.join(if cfg!(windows) { "redapi.exe" } else { "redapi" });
    if !force {
        if let Ok(meta) = std::fs::metadata(&exe) {
            if meta.len() == EMBEDDED.len() as u64 {
                return Some(exe);
            }
        }
    }
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("[redapi] 建目录失败 {}: {}", dir.display(), e);
        return None;
    }
    // 正在跑的时候文件是锁着的，换个名字写
    let tmp = dir.join(format!("redapi.{}.tmp", std::process::id()));
    if let Err(e) = std::fs::write(&tmp, EMBEDDED) {
        eprintln!("[redapi] 写临时文件失败 {}: {}", tmp.display(), e);
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755));
    }
    if let Err(e) = std::fs::rename(&tmp, &exe) {
        eprintln!("[redapi] 改名失败 {}: {}", exe.display(), e);
        let _ = std::fs::remove_file(&exe);
        if let Err(e2) = std::fs::rename(&tmp, &exe) {
            eprintln!("[redapi] 再试改名还是失败: {}", e2);
            return None;
        }
    }
    Some(exe)
}

/// 启动本地 RedAPI 服务。
///
/// 优先用内嵌的那份；没有内嵌再找 `exePath` 或启动器同目录的 `redapi.exe`。
#[tauri::command]
pub async fn redapi_start_service(
    exePath: Option<String>,
    baseUrl: Option<String>,
) -> Result<String, String> {
    let base = baseUrl
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_BASE_URL.to_string());

    if service_alive(&base).await {
        return Ok("already running".to_string());
    }

    let exe = match exePath.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        Some(p) => PathBuf::from(p),
        None => match ensure_embedded(false) {
            Some(p) => p,
            None => {
                let dir = std::env::current_exe()
                    .map_err(|e| format!("cannot locate launcher: {e}"))?
                    .parent()
                    .map(PathBuf::from)
                    .ok_or_else(|| "cannot locate launcher dir".to_string())?;
                dir.join(if cfg!(windows) { "redapi.exe" } else { "redapi" })
            }
        },
    };
    if !exe.is_file() {
        // 内嵌的旧副本可能正被占用，强制写一份新的
        match ensure_embedded(true) {
            Some(p) if p.is_file() => {}
            _ => return Err(format!("redapi not found: {}", exe.display())),
        }
    }

    let mut cmd = std::process::Command::new(&exe);
    // 不继承启动器的标准输出，否则服务一跑就把父进程的管道占住
    cmd.stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // 别弹黑窗
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn()
        .map_err(|e| format!("cannot start {}: {e}", exe.display()))?;

    // 等它把端口起起来，最多 10 秒
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        if service_alive(&base).await {
            return Ok(exe.display().to_string());
        }
    }
    Err("service did not respond in 10s".to_string())
}

/// 去掉文件名里的非法字符，保留扩展名
fn sanitize_name(raw: &str) -> String {
    let mut out: String = raw
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    out = out.trim().trim_matches('.').to_string();
    if out.is_empty() {
        out.push_str("projection.litematic");
    }
    if out.len() > 120 {
        let ext = out.rsplit('.').next().unwrap_or("").to_string();
        let keep = 120usize.saturating_sub(ext.len() + 1);
        out.truncate(keep);
        out.push('.');
        out.push_str(&ext);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::sanitize_name;

    #[test]
    fn keeps_normal_file_names() {
        assert_eq!(sanitize_name("活塞门.litematic"), "活塞门.litematic");
        assert_eq!(sanitize_name("  a b .litematic "), "a b .litematic");
    }

    #[test]
    fn replaces_path_separators() {
        assert_eq!(sanitize_name("a/b\\c:d.litematic"), "a_b_c_d.litematic");
    }

    #[test]
    fn falls_back_when_name_is_empty() {
        assert_eq!(sanitize_name("..."), "projection.litematic");
    }

    #[test]
    fn truncates_long_names_but_keeps_extension() {
        let long = format!("{}.litematic", "x".repeat(200));
        let out = sanitize_name(&long);
        assert!(out.len() <= 120, "实际长度: {}", out.len());
        assert!(out.ends_with(".litematic"));
    }

    /// 内嵌的服务要能解出来、能起、能应答
    #[tokio::test]
    #[ignore = "会真的起一个服务进程"]
    async fn embedded_service_starts() {
        assert!(!super::EMBEDDED.is_empty(), "没有内嵌 redapi.exe");
        let exe = super::ensure_embedded(false).expect("解不出内嵌的服务");
        assert!(exe.is_file(), "{}", exe.display());
        assert_eq!(
            std::fs::metadata(&exe).unwrap().len(),
            super::EMBEDDED.len() as u64
        );

        let started = super::redapi_start_service(None, None).await;
        assert!(started.is_ok(), "{:?}", started);
        let h = super::redapi_health(None).await.expect("health");
        assert!(h.ok);
        assert_eq!(h.sources, 7);
    }

    /// 连真实服务跑一遍，需要先 `pip install -e . && redapi` 起在本机 8787    #[tokio::test]
    #[ignore = "需要本地 RedAPI 服务"]
    async fn talks_to_a_live_server() {
        let h = super::redapi_health(None).await.expect("health");
        assert!(h.ok);
        assert_eq!(h.sources, 7);

        let page = super::redapi_search(
            None,
            Some("活塞门".into()),
            None,
            None,
            None,
            None,
            Some(1),
            Some(3),
        )
        .await
        .expect("search");
        assert!(!page.items.is_empty(), "搜不到条目");

        let uid = page.items[0].uid();
        let item = super::redapi_item(None, uid.clone()).await.expect("item");
        assert!(!item.title.is_empty());

        // 挑一个能直下的，落到 target/ 下验证下载链路
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("redapi-download");
        std::fs::create_dir_all(&dir).unwrap();
        let mut picked = None;
        for src in ["library", "mcschematic", "mcimg"] {
            let p = super::redapi_search(
                None,
                Some("门".into()),
                Some(src.into()),
                None,
                None,
                Some("litematica".into()),
                Some(1),
                Some(3),
            )
            .await
            .expect("search by source");
            if let Some(it) = p.items.first() {
                picked = Some(it.uid());
                break;
            }
        }
        let uid = picked.expect("找不到可下载条目");
        let path = dir.join(super::sanitize_name("door.litematic"));
        let c = super::make_client(None).unwrap();
        let n = c.download_to(&uid, &path).await.expect("download");
        assert!(n > 0, "下载到 0 字节");
        assert_eq!(std::fs::metadata(&path).unwrap().len(), n);
        println!("downloaded {} bytes -> {}", n, path.display());
        let _ = std::fs::remove_file(&path);
    }
}
