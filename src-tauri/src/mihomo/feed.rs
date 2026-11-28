use super::nodes::{self, Node};
use anyhow::{ensure, Context, Result};
use serde::Serialize;
use std::time::Duration;

#[derive(Serialize)]
pub(crate) struct Preview {
    pub name: String,
    pub used_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub expires_at: Option<String>,
    pub entries: Vec<Node>,
    pub skipped: Vec<String>,
}
pub fn url(s: &str) -> Result<url::Url> {
    let u = url::Url::parse(s).ok().context("订阅地址无效")?;
    ensure!(
        matches!(u.scheme(), "http" | "https") && u.host().is_some(),
        "订阅仅支持 HTTP 或 HTTPS"
    );
    Ok(u)
}
pub async fn read(link: &str, via: Option<String>) -> Result<Preview> {
    let u = url(link)?;
    let mut builder = reqwest::Client::builder()
        .no_proxy()
        .user_agent("clash.meta/1.19.34")
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(20));
    if let Some(p) = via {
        builder = builder.proxy(reqwest::Proxy::all(p).ok().context("订阅代理地址无效")?);
    }
    let mut r = builder
        .build()?
        .get(u.clone())
        .send()
        .await
        .map_err(|_| anyhow::anyhow!("订阅请求失败，请检查网络、代理和订阅地址"))?;
    ensure!(
        r.status().is_success(),
        "订阅服务返回 HTTP {}",
        r.status().as_u16()
    );
    let quota = r
        .headers()
        .get("subscription-userinfo")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let number = |key: &str| {
        quota
            .split(';')
            .filter_map(|s| s.trim().split_once('='))
            .find(|(k, _)| *k == key)
            .and_then(|(_, v)| v.trim().parse::<u64>().ok())
    };
    let used_bytes = number("upload")
        .zip(number("download"))
        .and_then(|(u, d)| u.checked_add(d));
    let total_bytes = number("total");
    let expires_at = number("expire").filter(|e| *e > 0).map(|e| format!("@{e}"));
    let name = u.host_str().unwrap_or_default().to_owned();
    const CAP: usize = 2 * 1024 * 1024;
    ensure!(
        r.content_length().unwrap_or(0) <= CAP as u64,
        "订阅超过 2 MiB"
    );
    let mut body = vec![];
    while let Some(b) = r.chunk().await.ok().context("订阅读取中断")? {
        ensure!(body.len() + b.len() <= CAP, "订阅超过 2 MiB");
        body.extend_from_slice(&b);
    }
    let (entries,skipped) = tokio::task::spawn_blocking(move || nodes::subscription(&body)).await??;
    Ok(Preview {
        name,
        entries,
        skipped,
        used_bytes,
        total_bytes,
        expires_at,
    })
}
