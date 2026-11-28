use super::nodes::Node;
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;

// 链只拥有顺序和描述。节点地址及凭据始终来自当前个人目录。
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Chain {
    pub id: String,
    pub name: String,
    pub hops: Vec<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub country: String,
}

impl Chain {
    pub fn entry(&self) -> Value {
        json!({"kind":"chain","id":self.id,"name":self.name,"hops":self.hops,"notes":self.notes,"country":self.country,"host":"","port":0,"username":"","password":""})
    }

    pub fn resolve(
        &self,
        max: usize,
        mut lookup: impl FnMut(&str) -> Result<Value>,
    ) -> Result<Route> {
        ensure!(
            (2..=max.clamp(2, 10)).contains(&self.hops.len()),
            "链路跳数须在 2 至 {} 之间",
            max.clamp(2, 10)
        );
        let mut seen = HashSet::new();
        let mut proxies = Vec::with_capacity(self.hops.len());
        for (i, id) in self.hops.iter().enumerate() {
            ensure!(
                !id.is_empty() && id != &self.id && seen.insert(id),
                "链路包含空、重复或自引用的跳点"
            );
            let mut outbound = lookup(id).map_err(|e| anyhow::anyhow!("第 {} 跳：{e}", i + 1))?;
            // 每一跳通过前一跳拨号，监听与 MATCH 只指向最后一跳。
            if i > 0 {
                outbound["dialer-proxy"] = json!(format!("hop-{i}"));
            }
            outbound["name"] = if i + 1 == self.hops.len() {
                json!("selected")
            } else {
                json!(format!("hop-{}", i + 1))
            };
            proxies.push(outbound);
        }
        Ok(Route {
            id: self.id.clone(),
            proxies,
        })
    }
}

pub(crate) struct Route {
    pub id: String,
    proxies: Vec<Value>,
}
impl Route {
    pub fn single(node: &Node) -> Result<Self> {
        Ok(Self {
            id: node.id.clone(),
            proxies: vec![node.outbound()?],
        })
    }
}

pub(crate) fn config(route: Option<&Route>, listener: &str) -> Value {
    let mut cfg = json!({"rules":["MATCH,REJECT"],"dns":{"enable":false},"geo-auto-update":false,"log-level":"info"});
    if let Some(r) = route {
        cfg["listeners"] = json!([{"name":listener,"type":"socks","listen":"127.0.0.1","port":0,"udp":false,"proxy":"selected"}]);
        cfg["proxies"] = json!(r.proxies);
        cfg["rules"] = json!(["MATCH,selected"]);
    }
    cfg
}

pub(crate) fn preview(route: &Route, reveal: bool) -> Result<String> {
    let mut cfg = config(Some(route), "manual");
    if !reveal {
        for p in cfg["proxies"].as_array_mut().unwrap() {
            for (key, v) in p.as_object_mut().unwrap() {
                if !matches!(
                    key.as_str(),
                    "name"
                        | "type"
                        | "port"
                        | "dialer-proxy"
                        | "udp"
                        | "tls"
                        | "network"
                        | "cipher"
                ) {
                    *v = json!("***");
                }
            }
        }
    }
    Ok(serde_yaml_ng::to_string(&cfg)?)
}
