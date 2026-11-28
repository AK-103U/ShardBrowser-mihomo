#[path = "archive.rs"]
mod archive;
#[path = "platform.rs"]
mod platform;
#[path = "upstream.rs"]
mod upstream;
pub(super) async fn install(root: &Path) -> Result<()> {
    upstream::install(root).await
}

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU8, Ordering},
        OnceLock,
    },
};
use tempfile::{NamedTempFile, TempDir};
use uuid::Uuid;

pub(super) const IDLE: u8 = 255;
pub(super) static PROGRESS: AtomicU8 = AtomicU8::new(IDLE);
pub(super) static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
const EXE: &str = if cfg!(windows) {
    "mihomo.exe"
} else {
    "mihomo"
};

fn tag() -> &'static str {
    #[derive(Deserialize)]
    struct Manifest<'a> {
        mihomo_version: &'a str,
    }
    static TAG: OnceLock<&str> = OnceLock::new();
    TAG.get_or_init(|| {
        serde_json::from_str::<Manifest>(include_str!("../../../runtime.json"))
            .expect("embedded runtime.json must contain mihomo_version")
            .mihomo_version
    })
}

#[derive(Serialize, Deserialize)]
struct Receipt {
    slot: Uuid,
    version: String,
}
impl Receipt {
    fn binary(&self, root: &Path) -> PathBuf {
        root.join(self.slot.to_string()).join(EXE)
    }
}
pub(super) fn binary(root:&Path)->Result<PathBuf>{
    Ok(receipt(root)?.context("请先安装 Mihomo")?.binary(root))
}
fn receipt(root: &Path) -> Result<Option<Receipt>> {
    match fs::read(root.join("current.json")) {
        Ok(b) => Ok(Some(
            serde_json::from_slice(&b).context("invalid Mihomo installation record")?,
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
pub(super) fn status(root: &Path) -> Result<Value> {
    let saved = receipt(root)?;
    let binary = saved.as_ref().map(|r| r.binary(root));
    let size = binary
        .as_ref()
        .and_then(|p| fs::metadata(p).ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .unwrap_or(0);
    let progress = PROGRESS.load(Ordering::Relaxed);
    Ok(
        json!({"installed": size > 0, "version": saved.filter(|_| size > 0).map(|r|r.version),
        "latest": tag(), "path": binary.filter(|_| size > 0), "size_bytes": size,
        "downloading": (progress != IDLE).then_some(progress), "processes": 0, "memory_mb": 0, "ports": []}),
    )
}

// 新内核已通过试运行时才原子切换收据。网络和解压错误不影响已有安装。
fn activate(root: &Path, stage: TempDir, old: Option<Receipt>) -> Result<()> {
    let new = Receipt {
        slot: Uuid::new_v4(),
        version: tag().to_owned(),
    };
    let dir = root.join(new.slot.to_string());
    let mut marker = NamedTempFile::new_in(root)?;
    serde_json::to_writer(&mut marker, &new)?;
    marker.as_file().sync_all()?;
    fs::rename(stage.path(), &dir)?;
    if let Err(e) = marker.persist(root.join("current.json")) {
        let _ = fs::remove_dir_all(&dir);
        return Err(e.into());
    }
    if let Some(old) = old {
        let _ = fs::remove_dir_all(root.join(old.slot.to_string()));
    }
    Ok(())
}
pub(super) fn remove(root: &Path) -> Result<()> {
    if let Some(old) = receipt(root)? {
        match fs::remove_file(old.binary(root)) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e).context("cannot remove Mihomo; it may still be in use"),
        }
        fs::remove_file(root.join("current.json"))?;
        let _ = fs::remove_dir(root.join(old.slot.to_string()));
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
