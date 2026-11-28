use super::{
    nodes::{Catalog, Node},
    route::{Chain, Route},
    subs,
};
use crate::space::{self, proxy::ProxyKind, Ticket};
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};

fn here(t: &Ticket) -> Result<()> {
    ensure!(t.team().is_none(), "链路目前仅在个人空间可用");
    t.still()?;
    Ok(())
}

fn resolve(c: &Catalog, chain: &Chain, t: &Ticket) -> Result<Route> {
    here(t)?;
    let old = c.chains.iter().find(|s| s.id == chain.id);
    let limit = usize::from(crate::settings::load()?.chain_max_hops.unwrap_or(3)).clamp(2, 10);
    let max = old.map_or(limit, |s| limit.max(s.hops.len()));
    let classic = space::proxy::list()?;
    let route=chain.resolve(max,|id|{
        ensure!(!c.chains.iter().any(|s|s.id==id),"链路不能作为跳点");
        if let Some(n)=c.nodes.iter().find(|n|n.id==id){return n.outbound();}
        let p=classic.iter().find(|p|p.id==id).context("代理不存在或已删除")?;
        ensure!(p.port!=0 && !p.host.trim().is_empty(),"代理没有有效的地址和端口");
        let mut v=json!({"type":match p.kind {ProxyKind::Socks5=>"socks5", ProxyKind::Https|ProxyKind::Http=>"http"},"server":p.host.trim_start_matches('[').trim_end_matches(']'),"port":p.port});
        if p.kind==ProxyKind::Https { v["tls"]=json!(true); }
        if !p.username.is_empty() {v["username"]=json!(p.username);}
        if !p.password.is_empty() {v["password"]=json!(p.password);}
        Ok(v)
    })?;
    t.still()?;
    Ok(route)
}

pub(crate) fn save(t: &Ticket, entry: Value) -> Result<Value, String> {
    here(t).map_err(subs::err)?;
    let mut chain: Chain = serde_json::from_value(entry).map_err(|_| "链路参数无效")?;
    subs::change(t, |c| {
        resolve(c, &chain, t)?;
        if chain.id.is_empty() {
            chain.id = format!("mh-chain-{}", uuid::Uuid::new_v4());
            c.chains.push(chain.clone());
        } else {
            let old = c
                .chains
                .iter_mut()
                .find(|old| old.id == chain.id)
                .context("要编辑的链路已不存在")?;
            *old = chain.clone();
        }
        Ok(chain.entry())
    })
}

pub(crate) fn delete(t: &Ticket, id: &str) -> Result<(), String> {
    here(t).map_err(subs::err)?;
    subs::change(t, |c| {
        let i = c
            .chains
            .iter()
            .position(|s| s.id == id)
            .context("链路已不存在")?;
        c.chains.remove(i);
        Ok(())
    })
}

pub(super) fn draft(t: &Ticket, entry: Value) -> Result<Route> {
    here(t)?;
    if entry["kind"] == "chain" {
        resolve(
            &subs::catalog()?,
            &serde_json::from_value(entry).context("链路参数无效")?,
            t,
        )
    } else {
        Route::single(&serde_json::from_value::<Node>(entry).context("节点参数无效")?)
    }
}

pub(super) fn saved(t: &Ticket, id: &str) -> Result<Route> {
    here(t)?;
    let c = subs::catalog()?;
    if let Some(chain) = c.chains.iter().find(|s| s.id == id) {
        return resolve(&c, chain, t);
    }
    if let Some(n) = c.nodes.iter().find(|s| s.id == id) {
        return Route::single(n);
    }
    bail!("节点或链路已删除")
}
