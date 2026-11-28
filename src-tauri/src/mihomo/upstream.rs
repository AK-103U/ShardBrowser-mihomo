use super::{activate, archive, platform, receipt, tag, EXE, PROGRESS};
use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{fs, path::Path, sync::atomic::Ordering, time::Duration};

const REPO: &str = "MetaCubeX/mihomo";
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    id: u64,
    name: String,
    size: u64,
    digest: Option<String>,
}

async fn body(mut resp: reqwest::Response, cap: u64, expected: Option<u64>) -> Result<Vec<u8>> {
    ensure!(
        resp.content_length().unwrap_or(0) <= cap,
        "download exceeds size limit"
    );
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        let total = bytes.len() as u64 + chunk.len() as u64;
        ensure!(total <= cap, "download exceeds size limit");
        if let Some(size) = expected {
            PROGRESS.store((total * 94 / size) as u8, Ordering::Relaxed);
        }
        bytes.extend_from_slice(&chunk);
    }
    if let Some(size) = expected {
        ensure!(size == bytes.len() as u64, "incomplete Mihomo archive");
    }
    Ok(bytes)
}

pub(super) fn verify(digest: Option<&str>, bytes: &[u8]) -> Result<()> {
    let hash = digest
        .and_then(|s| s.strip_prefix("sha256:"))
        .context("official release has no SHA-256 for this asset")?;
    ensure!(
        hash.len() == 64 && hash.eq_ignore_ascii_case(&format!("{:x}", Sha256::digest(bytes))),
        "Mihomo archive SHA-256 mismatch"
    );
    Ok(())
}

pub(super) async fn install(root: &Path) -> Result<()> {
    let candidates = platform::candidates(
        std::env::consts::OS,
        std::env::consts::ARCH,
        platform::cpu_level(),
        tag(),
    );
    ensure!(
        !candidates.is_empty(),
        "no supported Mihomo build for this platform"
    );
    let old = receipt(root)?;
    if old.as_ref().is_some_and(|r| {
        r.version == tag() && fs::metadata(r.binary(root)).is_ok_and(|m| m.is_file() && m.len() > 0)
    }) {
        return Ok(());
    }
    let client = reqwest::Client::builder()
        .https_only(true)
        .user_agent("ShardBrowser-Mihomo-Installer")
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(180))
        .build()?;
    let res = client
        .get(format!(
            "https://api.github.com/repos/{REPO}/releases/tags/{}",
            tag()
        ))
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .context("fetch Mihomo release metadata")?
        .error_for_status()?;
    let release: Release = serde_json::from_slice(&body(res, 2 << 20, None).await?)?;
    ensure!(release.tag_name == tag(), "unexpected Mihomo release");
    fs::create_dir_all(root)?;
    for name in candidates {
        let Some(asset) = release.assets.iter().find(|a| a.name == name) else {
            continue;
        };
        ensure!(
            asset.size > 0 && asset.size <= 64 << 20,
            "unexpected archive size"
        );
        let url = format!("https://github.com/{REPO}/releases/download/{}/{name}", tag());
        let res = match client.get(url).send().await.and_then(|r| r.error_for_status()) {
            Ok(r) => r,
            Err(primary) => {
                client.get(format!("https://api.github.com/repos/{REPO}/releases/assets/{}", asset.id))
                    .header(reqwest::header::ACCEPT, "application/octet-stream")
                    .send().await.and_then(|r| r.error_for_status())
                    .with_context(|| format!("official Mihomo download failed on both endpoints (first request: {primary})"))?
            }
        };
        let bytes = body(res, asset.size, Some(asset.size)).await?;
        verify(asset.digest.as_deref(), &bytes)?;
        let stage = tempfile::Builder::new().prefix("stage-").tempdir_in(root)?;
        let path = stage.path().join(EXE);
        tokio::task::spawn_blocking(move || archive::unpack(&bytes, &name, &path)).await??;
        PROGRESS.store(98, Ordering::Relaxed);
        if archive::compatible(stage.path(), tag()).await? {
            return activate(root, stage, old);
        }
        PROGRESS.store(0, Ordering::Relaxed);
    }
    bail!("the pinned Mihomo release has no compatible executable for this computer")
}
