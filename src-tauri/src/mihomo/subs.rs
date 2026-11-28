use super::{
    feed,
    nodes::{Catalog, Node, Subscription},
};
use crate::space::{self, Ticket};
use anyhow::{ensure, Context, Result};
use std::sync::Mutex;

pub(super) fn personal(epoch: Option<u64>) -> Result<Ticket, String> {
    let t = space::window_ticket(epoch).map_err(err)?;
    if t.team().is_some() {
        return Err("Mihomo 节点目前仅在个人空间可用".into());
    }
    t.still().map_err(err)?;
    Ok(t)
}
pub(super) fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn path() -> Result<std::path::PathBuf> {
    Ok(crate::store::local_root()?.join("mihomo-nodes.json"))
}
pub(crate) fn catalog() -> Result<Catalog> {
    Catalog::load(&path()?)
}
pub(super) fn node(id: &str) -> Result<Node> {
    catalog()?
        .nodes
        .into_iter()
        .find(|n| n.id == id)
        .context("节点不存在或已删除")
}
fn change<T>(t: &Ticket, action: impl FnOnce(&mut Catalog) -> Result<T>) -> Result<T, String> {
    static WRITE: Mutex<()> = Mutex::new(());
    let _g = WRITE.lock().map_err(err)?;
    let p = path().map_err(err)?;
    let mut c = Catalog::load(&p).map_err(err)?;
    let out = action(&mut c).map_err(err)?;
    t.still().map_err(err)?;
    c.store(&p).map_err(err)?;
    Ok(out)
}
fn via(id: Option<&str>) -> Result<Option<String>> {
    id.map(|id| {
        let p = space::proxy::get(id)?.context("订阅代理必须是已保存的 HTTP(S) 或 SOCKS5 代理")?;
        Ok(p.to_proxy_server_arg()
            .replacen("socks5://", "socks5h://", 1))
    })
    .transpose()
}
#[tauri::command]
pub(crate) async fn proxy_sub_preview(
    url: String,
    via: Option<String>,
    epoch: Option<u64>,
) -> Result<feed::Preview, String> {
    let t = personal(epoch)?;
    let route = self::via(via.as_deref()).map_err(err)?;
    t.still().map_err(err)?;
    let out = feed::read(&url, route).await.map_err(err)?;
    t.still().map_err(err)?;
    Ok(out)
}
#[tauri::command]
pub(crate) fn proxy_sub_add(
    sub: Subscription,
    entries: Vec<Node>,
    epoch: Option<u64>,
) -> Result<Subscription, String> {
    let t = personal(epoch)?;
    feed::url(&sub.url).map_err(err)?;
    change(&t, |c| c.add(sub, entries))
}
#[tauri::command]
pub(crate) fn proxy_sub_list() -> Result<Vec<Subscription>, String> {
    let t = Ticket::now();
    if t.team().is_some() {
        return Ok(vec![]);
    }
    let out = catalog().map_err(err)?.subscriptions;
    t.still().map_err(err)?;
    Ok(out)
}
#[tauri::command]
pub(crate) fn proxy_sub_delete(id: String, epoch: Option<u64>) -> Result<(), String> {
    let t = personal(epoch)?;
    change(&t, |c| {
        ensure!(c.subscriptions.iter().any(|s| s.id == id), "订阅不存在");
        c.subscriptions.retain(|s| s.id != id);
        c.nodes.retain(|n| n.subscription.as_ref() != Some(&id));
        Ok(())
    })
}
#[tauri::command]
pub(crate) fn proxy_sub_save(
    sub: Subscription,
    epoch: Option<u64>,
) -> Result<Subscription, String> {
    let t = personal(epoch)?;
    feed::url(&sub.url).map_err(err)?;
    change(&t, |c| {
        let s = c
            .subscriptions
            .iter_mut()
            .find(|s| s.id == sub.id)
            .context("订阅不存在")?;
        s.name = sub.name;
        s.url = sub.url;
        s.via = sub.via;
        s.interval_hours = sub.interval_hours;
        s.auto_add = sub.auto_add;
        Ok(s.clone())
    })
}
