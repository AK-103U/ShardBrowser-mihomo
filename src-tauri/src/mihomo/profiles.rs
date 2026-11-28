use super::{chains, component, root, route, runner};
use crate::space::{
    proxy::{ProxyEntry, ProxyKind},
    Ticket,
};
use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
#[cfg(test)]
mod tests;
use std::sync::{Arc, Mutex, Weak};

// 配置持有强引用。注册表只用于查找，不延长监听的生命周期。
type Core = Mutex<runner::Run>;
struct Owner {
    profile: String,
    share: Option<[u8; 32]>,
    core: Weak<Core>,
    owner: Weak<()>,
}
static OWNERS: Mutex<Vec<Owner>> = Mutex::new(Vec::new());

pub(crate) struct Lease {
    core: Arc<Core>,
    _owner: Arc<()>,
    port: u16,
}
impl Lease {
    pub(crate) fn check(&self) -> Result<()> {
        ensure!(
            self.core.lock().unwrap().alive()?,
            "此配置的 Mihomo 进程已退出"
        );
        Ok(())
    }
    pub(crate) fn endpoint(&self, id: &str) -> ProxyEntry {
        ProxyEntry {
            id: id.into(),
            name: String::new(),
            kind: ProxyKind::Socks5,
            host: "127.0.0.1".into(),
            port: self.port,
            username: String::new(),
            password: String::new(),
            country: String::new(),
            notes: String::new(),
        }
    }
}

pub(crate) async fn acquire(profile: &str, id: &str) -> Result<Lease> {
    let t = Ticket::now();
    let _guard = component::LOCK.lock().await;
    let route = chains::saved(&t, id)?;
    let base = root()?;
    let exe = component::binary(&base)?;
    ensure!(exe.is_file(), "找不到已安装的 Mihomo 内核");
    let shared = crate::settings::load()?.mihomo_process_mode.as_deref() != Some("per_profile");
    // 同一 ID 的链路被编辑后也不能复用旧出口。
    let share = shared
        .then(|| -> Result<[u8; 32]> {
            Ok(Sha256::digest(serde_json::to_vec(&(
                id,
                t.epoch(),
                &exe,
                route::config(Some(&route), "shared"),
            ))?)
            .into())
        })
        .transpose()?;
    let found = {
        let mut owners = OWNERS.lock().unwrap();
        owners.retain(|x| x.owner.strong_count() > 0);
        owners
            .iter()
            .filter(|x| share.is_some() && x.share == share)
            .find_map(|x| {
                let core = x.core.upgrade()?;
                let live = core.lock().unwrap().alive().unwrap_or(false);
                live.then_some(core)
            })
    };
    let core = match found {
        Some(c) => c,
        None => Arc::new(Mutex::new(runner::launch(&exe, &base, Some(&route)).await?)),
    };
    t.still()?;
    let port = core.lock().unwrap().port.context("Mihomo 未建立配置监听")?;
    let owner = Arc::new(());
    OWNERS.lock().unwrap().push(Owner {
        profile: profile.into(),
        share,
        core: Arc::downgrade(&core),
        owner: Arc::downgrade(&owner),
    });
    Ok(Lease {
        core,
        port,
        _owner: owner,
    })
}

pub(crate) fn status() -> (usize, Vec<serde_json::Value>) {
    let mut cores = std::collections::HashSet::new();
    let mut ports = Vec::new();
    let mut owners = OWNERS.lock().unwrap();
    owners.retain(|x| {
        if x.owner.strong_count() == 0 {
            return false;
        }
        let Some(core) = x.core.upgrade() else {
            return false;
        };
        let mut r = core.lock().unwrap();
        if !r.alive().unwrap_or(false) {
            return false;
        }
        cores.insert(Arc::as_ptr(&core));
        ports.push(serde_json::json!({"profile_id":x.profile, "port":r.port}));
        true
    });
    (cores.len(), ports)
}
