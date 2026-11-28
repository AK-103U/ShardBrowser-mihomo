use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs, io,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Node {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub country: String,
    #[serde(default)]
    pub notes: String,
    pub subscription: Option<String>,
    pub udp: Option<bool>,
    pub params: BTreeMap<String, String>,
}

// 只映射节点参数，不接受文件、脚本、嵌套代理、接口或监听设置。
const STRINGS: &[(&str, &str)] = &[
    ("uuid", "uuid"),
    ("password", "password"),
    ("cipher", "cipher"),
    ("flow", "flow"),
    ("network", "network"),
    ("client-fingerprint", "fp"),
    ("obfs", "obfs"),
    ("obfs-password", "obfs_password"),
    ("congestion-controller", "congestion"),
];
fn scalar(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}
impl Node {
    fn parse(v: &Value) -> Option<Self> {
        let kind = v["type"].as_str()?.to_string();
        let host = v["server"].as_str()?.to_string();
        let port = scalar(&v["port"])?.parse().ok()?;
        let mut params = BTreeMap::new();
        for &(key, param) in STRINGS {
            if let Some(val) = scalar(&v[key]) {
                params.insert(param.into(), val);
            }
        }
        for (value, key) in [
            (&v["servername"], "sni"),
            (&v["sni"], "sni"),
            (&v["alterId"], "alter_id"),
            (&v["ws-opts"]["path"], "path"),
            (&v["ws-opts"]["headers"]["Host"], "ws_host"),
            (&v["grpc-opts"]["grpc-service-name"], "grpc_service"),
            (&v["reality-opts"]["public-key"], "pbk"),
            (&v["reality-opts"]["short-id"], "sid"),
        ] {
            if let Some(s) = scalar(value) {
                params.insert(key.into(), s);
            }
        }
        if v["tls"] == true || v["reality-opts"].is_object() {
            params.insert(
                "security".into(),
                if v["reality-opts"].is_object() {
                    "reality"
                } else {
                    "tls"
                }
                .into(),
            );
        }
        if v["skip-cert-verify"] == true {
            params.insert("skip_cert".into(), "true".into());
        }
        if let Some(a) = v["alpn"].as_array() {
            params.insert(
                "alpn".into(),
                a.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(","),
            );
        }
        // 遇到不支持的传输或证书设置，不能悄悄降级为普通 TCP。
        if [
            "plugin",
            "dialer-proxy",
            "certificate",
            "private-key",
            "ca",
            "ca-str",
            "fingerprint",
            "ech-opts",
            "smux",
            "ip-version",
            "interface-name",
            "http-opts",
            "h2-opts",
            "http-upgrade-opts",
        ]
        .iter()
        .any(|k| !v[*k].is_null())
        {
            return None;
        }
        let n = Self {
            id: String::new(),
            name: v["name"].as_str().unwrap_or(&host).into(),
            kind,
            host,
            port,
            username: String::new(),
            password: String::new(),
            country: String::new(),
            notes: String::new(),
            subscription: None,
            udp: v["udp"].as_bool(),
            params,
        };
        n.outbound().ok()?;
        Some(n)
    }
    pub fn outbound(&self) -> Result<Value> {
        let p = &self.params;
        ensure!(
            self.port != 0
                && !self.host.is_empty()
                && self.host.len() <= 253
                && !self
                    .host
                    .contains(|c: char| c.is_whitespace() || c.is_control()),
            "节点地址无效"
        );
        let required: &[&str] = match self.kind.as_str() {
            "ss" => &["cipher", "password"],
            "vmess" | "vless" => &["uuid"],
            "tuic" => &["uuid", "password"],
            "hysteria2" | "trojan" => &["password"],
            _ => bail!("不支持的节点协议"),
        };
        ensure!(
            required
                .iter()
                .all(|k| p.get(*k).is_some_and(|s| !s.is_empty())),
            "节点缺少协议凭据"
        );
        ensure!(
            p.get("network")
                .is_none_or(|s| matches!(s.as_str(), "tcp" | "ws" | "grpc")),
            "不支持的传输方式"
        );
        let mut v = json!({"name":"selected","type":self.kind,"server":self.host,"port":self.port,"udp":self.udp.unwrap_or(true)});
        for &(key, param) in STRINGS {
            if let Some(s) = p.get(param) {
                v[key] = json!(s);
            }
        }
        if self.kind == "vmess" {
            if v["cipher"].is_null() {
                v["cipher"] = json!("auto");
            }
            v["alterId"] = json!(p
                .get("alter_id")
                .map(|s| s.parse::<u16>())
                .transpose()?
                .unwrap_or(0));
        }
        if let Some(s) = p.get("sni") {
            v[if matches!(self.kind.as_str(), "vless" | "vmess") {
                "servername"
            } else {
                "sni"
            }] = json!(s);
        }
        if p.get("security")
            .is_some_and(|s| matches!(s.as_str(), "tls" | "reality"))
        {
            v["tls"] = json!(true);
        }
        if p.get("skip_cert").is_some_and(|s| s == "true") {
            v["skip-cert-verify"] = json!(true);
        }
        if let Some(s) = p.get("alpn") {
            v["alpn"] = json!(s.split(',').collect::<Vec<_>>());
        }
        for (param, section, key) in [
            ("pbk", "reality-opts", "public-key"),
            ("sid", "reality-opts", "short-id"),
            ("path", "ws-opts", "path"),
            ("grpc_service", "grpc-opts", "grpc-service-name"),
        ] {
            if let Some(s) = p.get(param) {
                v[section][key] = json!(s);
            }
        }
        if let Some(s) = p.get("ws_host") {
            v["ws-opts"]["headers"]["Host"] = json!(s);
        }
        Ok(v)
    }
}

#[derive(Deserialize)]
struct Feed {
    proxies: Vec<Value>,
}
pub fn parse(bytes: &[u8]) -> Result<Vec<Node>> {
    let feed: Feed = serde_yaml_ng::from_slice(bytes)
        .map_err(|_| anyhow::anyhow!("需要含 proxies 列表的 Clash/Mihomo YAML 订阅"))?;
    ensure!(feed.proxies.len() <= 10000, "订阅节点过多");
    let nodes: Vec<_> = feed.proxies.iter().filter_map(Node::parse).collect();
    ensure!(!nodes.is_empty(), "订阅中没有可导入的受支持节点");
    Ok(nodes)
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Subscription {
    pub id: String,
    pub name: String,
    pub url: String,
    pub via: Option<String>,
    pub interval_hours: u32,
    pub auto_add: bool,
    pub updated_at: Option<String>,
    pub used_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub expires_at: Option<String>,
    pub error: Option<String>,
}
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Catalog {
    #[serde(default)]
    pub chains: Vec<super::route::Chain>,
    pub subscriptions: Vec<Subscription>,
    pub nodes: Vec<Node>,
}
impl Catalog {
    pub fn load(path: &Path) -> Result<Self> {
        match fs::read(path) {
            Ok(b) => serde_json::from_slice(&b).context("无法读取 Mihomo 节点文件；未覆盖原文件"),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }
    pub fn store(&self, path: &Path) -> Result<()> {
        let dir = path.parent().context("节点目录不存在")?;
        fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut tmp, self)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    }
    pub fn add(&mut self, mut sub: Subscription, mut selected: Vec<Node>) -> Result<Subscription> {
        ensure!(
            !selected.is_empty() && selected.len() <= 10000,
            "请选择订阅节点"
        );
        sub.id = Uuid::new_v4().to_string();
        sub.updated_at = Some(now());
        sub.error = None;
        for n in &mut selected {
            n.outbound()?;
            n.id = format!("mh-{}", Uuid::new_v4());
            n.subscription = Some(sub.id.clone());
        }
        self.nodes.extend(selected);
        self.subscriptions.push(sub.clone());
        Ok(sub)
    }
}
pub fn now() -> String {
    format!(
        "@{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
    )
}
