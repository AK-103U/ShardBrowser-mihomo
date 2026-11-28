pub(crate) mod chains;
mod component;
mod extra;
mod feed;
mod links;
pub(crate) mod manual;
mod nodes;
pub(crate) mod profiles;
mod route;
mod runner;
pub(crate) mod subs;
use anyhow::Result;
use component::{remove, status, IDLE, LOCK, PROGRESS};
use serde_json::json;
use serde_json::Value;
use std::{path::PathBuf, sync::atomic::Ordering};
use subs::{err, personal};

fn root() -> Result<PathBuf> {
    Ok(crate::store::local_root()?
        .join("components")
        .join("mihomo"))
}

#[tauri::command]
pub(crate) fn mihomo_config_preview(
    entry: Value,
    reveal: bool,
    epoch: Option<u64>,
) -> Result<String, String> {
    let t = personal(epoch)?;
    let route = chains::draft(&t, entry).map_err(err)?;
    let text = route::preview(&route, reveal).map_err(err)?;
    t.still().map_err(err)?;
    Ok(text)
}

pub(crate) async fn test_node(
    t: &crate::space::Ticket,
    entry: Value,
) -> Result<crate::space::proxy::TestSnapshot, String> {
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(3);
    let route = chains::draft(t, entry).map_err(err)?;
    let _permit = SLOTS.acquire().await.map_err(err)?;
    t.still().map_err(err)?;
    let mut run = {
        let _guard = LOCK.lock().await;
        t.still().map_err(err)?;
        let dir = root().map_err(err)?;
        let exe = component::binary(&dir).map_err(err)?;
        Some(
            runner::launch(&exe, &dir, Some(&route))
                .await
                .map_err(err)?,
        )
    };
    let port = run.as_ref().and_then(|r| r.port).ok_or("测试监听未建立")?;
    let result = crate::space::proxy::measure_node(&route.id, port, t).await;
    runner::stop(&mut run).await.map_err(err)?;
    result.map_err(err)
}

#[tauri::command]
pub(crate) async fn mihomo_status() -> Result<Value, String> {
    let mut v = status(&root().map_err(err)?).map_err(err)?;
    let mut run = runner::RUN.lock().await;
    runner::refresh(&mut run).map_err(err)?;
    let (count, mut ports) = profiles::status();
    v["manual_running"] = json!(run.is_some());
    v["processes"] = json!(count + usize::from(run.is_some()));
    if let Some(r) = run.as_ref() {
        if let Some(port) = r.port {
            ports.push(json!({"port":port,"profile_id":""}));
        }
    }
    v["ports"] = json!(ports);
    Ok(v)
}
#[tauri::command]
pub(crate) async fn mihomo_download() -> Result<(), String> {
    let _lock = LOCK.try_lock().map_err(|_| "Mihomo component is busy")?;
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            PROGRESS.store(IDLE, Ordering::Relaxed);
        }
    }
    let _reset = Reset;
    PROGRESS.store(0, Ordering::Relaxed);
    component::install(&root().map_err(|e| e.to_string())?)
        .await
        .map_err(|e| format!("{e:#}"))
}
#[tauri::command]
pub(crate) async fn mihomo_remove() -> Result<(), String> {
    let _lock = LOCK.try_lock().map_err(|_| "Mihomo component is busy")?;
    let mut run = runner::RUN.lock().await;
    runner::refresh(&mut run).map_err(err)?;
    if run.is_some() || profiles::status().0 > 0 {
        return Err("请先停止正在运行的内核".into());
    }
    root()
        .and_then(|p| remove(&p))
        .map_err(|e| format!("{e:#}"))
}

async fn launch(t: &crate::space::Ticket, id: Option<&str>) -> Result<runner::Run, String> {
    let route = id.map(|id| chains::saved(t, id)).transpose().map_err(err)?;
    let root = root().map_err(err)?;
    let exe = component::binary(&root).map_err(err)?;
    t.still().map_err(err)?;
    let mut owned = Some(
        runner::launch(&exe, &root, route.as_ref())
            .await
            .map_err(err)?,
    );
    if let Err(e) = t.still() {
        let _ = runner::stop(&mut owned).await;
        return Err(err(e));
    }
    Ok(owned.unwrap())
}
#[tauri::command]
pub(crate) async fn mihomo_start(id: Option<String>, epoch: Option<u64>) -> Result<(), String> {
    let t = personal(epoch)?;
    let _lock = LOCK.try_lock().map_err(|_| "内核正在忙")?;
    let mut slot = runner::RUN.lock().await;
    runner::refresh(&mut slot).map_err(err)?;
    if slot
        .as_ref()
        .is_some_and(|r| r.port.is_some() || id.is_none())
    {
        return Err("请先停止当前节点".into());
    }
    let next = launch(&t, id.as_deref()).await?;
    runner::stop(&mut slot).await.map_err(err)?;
    *slot = Some(next);
    Ok(())
}
#[tauri::command]
pub(crate) async fn mihomo_stop() -> Result<(), String> {
    shutdown().await
}
pub(crate) async fn shutdown() -> Result<(), String> {
    let mut slot = runner::RUN.lock().await;
    runner::stop(&mut slot).await.map_err(err)
}
#[tauri::command]
pub(crate) async fn mihomo_restart(epoch: Option<u64>) -> Result<(), String> {
    let t = personal(epoch)?;
    let _lock = LOCK.try_lock().map_err(|_| "内核正在忙")?;
    let mut slot = runner::RUN.lock().await;
    runner::refresh(&mut slot).map_err(err)?;
    let id = slot.as_ref().ok_or("内核未运行")?.id.clone();
    runner::stop(&mut slot).await.map_err(err)?;
    *slot = Some(launch(&t, id.as_deref()).await?);
    Ok(())
}
#[tauri::command]
pub(crate) async fn mihomo_log() -> Result<Vec<String>, String> {
    let mut slot = runner::RUN.lock().await;
    runner::refresh(&mut slot).map_err(err)?;
    Ok(slot
        .iter()
        .map(|r| match r.port {
            Some(p) => format!("SOCKS5 127.0.0.1:{p}"),
            None => "Mihomo 待命，无监听端口".into(),
        })
        .collect())
}
