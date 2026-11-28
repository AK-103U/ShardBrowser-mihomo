use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose as b64, Engine};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{
    borrow::Cow,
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
    /// 来源中没有建模的 Mihomo 字段，生成配置时原样带上，界面只读。
    /// 与 `params` 生成的同名字段冲突时以 `params` 为准。
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// `params` 到 Mihomo 字段的直接映射，生成配置时使用。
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
/// 读取来源时只认 Mihomo 对该协议实际使用的字段，其余字段进入 `extra`，
/// 以免把内核会忽略的字段（例如 Trojan 的 servername）改写成生效的设置。
const FIELDS: &[(&str, &str, &[&str])] = &[
    ("uuid", "uuid", &["vmess", "vless", "tuic"]),
    ("password", "password", &["ss", "trojan", "hysteria2", "anytls", "tuic"]),
    ("cipher", "cipher", &["ss", "vmess"]),
    ("flow", "flow", &["vless"]),
    ("network", "network", &["vless", "vmess", "trojan"]),
    ("client-fingerprint", "fp", &["vless", "vmess", "trojan", "anytls"]),
    ("obfs", "obfs", &["hysteria2"]),
    ("obfs-password", "obfs_password", &["hysteria2"]),
    ("congestion-controller", "congestion", &["tuic"]),
    ("servername", "sni", &["vless", "vmess"]),
    ("sni", "sni", &["trojan", "hysteria2", "anytls", "tuic"]),
    ("alterId", "alter_id", &["vmess"]),
    ("ports", "ports", &["hysteria2"]),
    ("up", "up", &["hysteria2"]),
    ("down", "down", &["hysteria2"]),
];
/// 节点自身的字段，不能出现在 `extra` 中。
const COMMON: &[&str] = &["name", "type", "server", "port", "udp"];
/// 会绕开本地链路或绑定本机网络的字段：导入时拒绝整个节点，而不是悄悄删掉后改变路由。
const BLOCKED: &[&str] = &["dialer-proxy", "interface-name", "routing-mark"];
/// 这些字段可以是 PEM 文本，也可以是本机文件路径；只接受 PEM 文本。
const FILES: &[&str] = &["certificate", "private-key", "ca"];
const NETWORKS: &[&str] = &["tcp", "ws", "http", "h2", "grpc", "xhttp"];
const MAX_EXTRA: usize = 64 * 1024;

pub(crate) fn scalar(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}
/// 订阅里的布尔值常写成字符串或 0/1。
fn boolish(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => match n.as_u64()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        },
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        },
        _ => None,
    }
}
fn list(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Array(a) => a.iter().map(Value::as_str).collect::<Option<Vec<_>>>().map(|a| a.join(",")),
        _ => None,
    }
}
const TYPES: &[&str] = &["anytls", "hysteria2", "ss", "trojan", "tuic", "vless", "vmess"];
pub fn supports(kind: &str) -> bool { TYPES.contains(&kind) || super::extra::KINDS.contains(&kind) }
pub fn protocol_error(kind: &str) -> String {
    match kind {
        "shadowquic"|"gost-relay"|"sudoku"|"masque"|"trusttunnel"|"openvpn"|"tailscale"|"zerotier"|"easytier" => format!("已识别 {kind}，此版本尚未支持该节点格式"),
        "socks5"|"http" => "普通 SOCKS5 或 HTTP 代理请在代理列表中单独添加".into(),
        "direct"|"dns"|"reject"|"rematch" => "内核策略不是可导入的代理节点".into(),
        _ => "无法识别代理协议".into(),
    }
}
const SESSIONS: &[(&str,&str)] = &[("idle-session-check-interval","idle_session_check_interval"),("idle-session-timeout","idle_session_timeout"),("min-idle-session","min_idle_session")];
impl Node {
    fn parse(v: &Value) -> Result<Self> {
        let obj = v.as_object().context("节点须为对象")?;
        let raw = scalar(&v["type"]).context("节点缺少 type")?.to_ascii_lowercase();
        let kind = if raw=="hy2" {"hysteria2"} else {&raw};
        ensure!(supports(kind), "{}", protocol_error(kind));
        let port = if kind=="mieru" && v.get("port-range").is_some_and(|r|!r.is_null()) {
            ensure!(v.get("port").is_none_or(Value::is_null),"Mieru 的 port 与 port-range 不能同时设置");
            range_start(&v["port-range"])?
        } else { scalar(&v["port"]).and_then(|s|s.trim().parse().ok()).context("节点端口无效")? };
        let host=scalar(&v["server"]).map(|s|s.trim().to_string()).filter(|s|!s.is_empty()).context("节点缺少服务器地址")?;
        let params = if super::extra::KINDS.contains(&kind) { super::extra::params(kind,v)? } else { Self::params(v,kind) };
        let udp=v.get("udp").filter(|u|!u.is_null()).map(|u|boolish(u).context("udp 必须为布尔值")).transpose()?;
        let name=scalar(&v["name"]).map(|s|s.trim().to_string()).filter(|s|!s.is_empty()).unwrap_or_else(||host.clone());
        let mut n = Self {id:String::new(),name,kind:kind.into(),host,port,username:String::new(),password:String::new(),country:String::new(),notes:String::new(),subscription:None,udp,params,extra:Map::new()};
        let base = n.emit()?;
        n.extra = diff(obj, &base, true);
        let emitted = n.outbound()?;
        if emitted["udp"]==false {ensure!(n.udp!=Some(true),"该节点版本不支持 UDP");n.udp=Some(false);}
        Ok(n)
    }
    pub(crate) fn from_value(v:&Value)->Result<Self>{Self::parse(v)}
    /// 尽量把常用字段读进 `params`，读不懂的形状留给 `extra` 原样保存。
    fn params(v: &Value, kind: &str) -> BTreeMap<String,String> {
        let mut params = BTreeMap::new();
        let mut put = |key: &str, val: Option<String>| { if let Some(s) = val { params.insert(key.to_string(), s); } };
        for &(field, key, kinds) in FIELDS {
            if kinds.contains(&kind) { put(key, scalar(&v[field])); }
        }
        if kind == "anytls" {
            for &(field,key) in SESSIONS { put(key, scalar(&v[field])); }
        }
        if matches!(kind, "vless" | "vmess" | "trojan") {
            put("path", scalar(&v["ws-opts"]["path"]));
            put("ws_host", scalar(&v["ws-opts"]["headers"]["Host"]));
            put("grpc_service", scalar(&v["grpc-opts"]["grpc-service-name"]));
        }
        if kind == "vless" {
            put("pbk", scalar(&v["reality-opts"]["public-key"]));
            put("sid", scalar(&v["reality-opts"]["short-id"]));
        }
        if matches!(kind, "vless" | "vmess") {
            if kind == "vless" && v["reality-opts"].is_object() { put("security", Some("reality".into())); }
            else if boolish(&v["tls"]) == Some(true) { put("security", Some("tls".into())); }
        }
        if kind != "ss" {
            put("skip_cert", boolish(&v["skip-cert-verify"]).map(|b| b.to_string()));
            put("alpn", list(&v["alpn"]));
        }
        params
    }
    /// 生成 Mihomo 出站：先写 `params`，再并入 `extra`，最后统一校验。
    pub fn outbound(&self) -> Result<Value> {
        let mut v = self.emit()?;
        ensure!(!self.extra.keys().any(|k| COMMON.contains(&k.as_str())), "节点附加选项无效");
        ensure!(serde_json::to_string(&self.extra)?.len() <= MAX_EXTRA, "节点附加选项过大");
        merge(v.as_object_mut().expect("outbound object"), &self.extra);
        guard(&v, &self.kind)?;
        if TYPES.contains(&self.kind.as_str()) {
            let need: &[&[&str]] = match self.kind.as_str() {
                "ss" => &[&["cipher", "password"]],
                "vmess" | "vless" => &[&["uuid"]],
                "tuic" => &[&["uuid", "password"], &["token"]],
                _ => &[&["password"]],
            };
            let filled = |k: &&str| scalar(&v[*k]).is_some_and(|s| !s.is_empty());
            ensure!(need.iter().any(|set| set.iter().all(filled)), "节点缺少协议凭据");
            ensure!(
                v.get("network").is_none_or(|n| n.as_str().is_some_and(|n| NETWORKS.contains(&n))),
                "不支持的传输方式"
            );
        }
        Ok(v)
    }
    /// 只由 `params` 生成的出站，不含 `extra`。
    fn emit(&self) -> Result<Value> {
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
        let mut v = json!({"name":"selected","type":self.kind,"server":self.host,"port":self.port,"udp":self.udp.unwrap_or(true)});
        if super::extra::KINDS.contains(&self.kind.as_str()) {
            if self.kind=="mieru" && p.contains_key("port-range") {v.as_object_mut().unwrap().remove("port");}
            super::extra::emit(&self.kind,p,&mut v)?;return Ok(v);
        }
        ensure!(TYPES.contains(&self.kind.as_str()), "不支持的节点协议");
        if self.kind == "anytls" {for &(field,key) in SESSIONS { if let Some(n)=p.get(key).filter(|s|!s.is_empty()){v[field]=json!(n.trim().parse::<u32>().context("AnyTLS 会话参数须为非负整数")?);} } }
        if self.kind == "hysteria2" {
            if let Some(ports) = p.get("ports").filter(|v| !v.trim().is_empty()) {
                ensure!(ports.split(',').all(|part| {
                    let part = part.trim();
                    let (a,b) = part.split_once('-').unwrap_or((part,part));
                    matches!((a.trim().parse::<u16>(),b.trim().parse::<u16>()),(Ok(a),Ok(b)) if a>0 && a<=b)
                }), "HY2 跳端口格式无效");
                v["ports"] = json!(ports);
            }
            for key in ["up", "down"] {
                if let Some(value) = p.get(key).filter(|v| !v.is_empty()) { v[key] = json!(value); }
            }
        }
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
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.trim().parse::<u16>())
                .transpose()
                .context("VMess alterId 无效")?
                .unwrap_or(0));
        }
        if let Some(s) = p.get("sni") {
            v[if matches!(self.kind.as_str(), "vless" | "vmess") {
                "servername"
            } else {
                "sni"
            }] = json!(s);
        }
        ensure!(p.get("plugin").is_none_or(|s|s.is_empty()), "SS 插件设置无效");
        if p.get("security")
            .is_some_and(|s| matches!(s.as_str(), "tls" | "reality"))
        {
            v["tls"] = json!(true);
        }
        if let Some(s)=p.get("skip_cert") {
            v["skip-cert-verify"] = json!(s.parse::<bool>().context("证书校验设置无效")?);
        }
        if let Some(s) = p.get("alpn").filter(|s|!s.trim().is_empty()) {
            v["alpn"] = json!(s.split(',').map(str::trim).filter(|s|!s.is_empty()).collect::<Vec<_>>());
        }
        for (param, section, key) in [
            ("pbk", "reality-opts", "public-key"),
            ("sid", "reality-opts", "short-id"),
            ("path", "ws-opts", "path"),
            ("grpc_service", "grpc-opts", "grpc-service-name"),
        ] {
            if let Some(s) = p.get(param).filter(|s|!s.is_empty()) {
                v[section][key] = json!(s);
            }
        }
        if let Some(s) = p.get("ws_host") {
            v["ws-opts"]["headers"]["Host"] = json!(s);
        }
        Ok(v)
    }
}

fn range_start(v:&Value)->Result<u16>{v.as_str().and_then(|s|s.split_once('-')).and_then(|(a,_)|a.trim().parse::<u16>().ok()).filter(|p|*p>0).context("Mieru 端口范围无效")}

/// 来源中 `base` 没有生成的部分；对象逐层比较，已生成的标量以 `params` 为准。
fn diff(input: &Map<String, Value>, base: &Value, top: bool) -> Map<String, Value> {
    let mut out = Map::new();
    for (k, v) in input {
        if v.is_null() || top && COMMON.contains(&k.as_str()) {
            continue;
        }
        match (v, base.get(k)) {
            (_, None | Some(Value::Null)) => {
                out.insert(k.clone(), v.clone());
            }
            (Value::Object(a), Some(b @ Value::Object(_))) => {
                let d = diff(a, b, false);
                if !d.is_empty() {
                    out.insert(k.clone(), Value::Object(d));
                }
            }
            _ => {}
        }
    }
    out
}

fn merge(dst: &mut Map<String, Value>, src: &Map<String, Value>) {
    for (k, v) in src {
        match (dst.get_mut(k), v) {
            (None, _) => {
                dst.insert(k.clone(), v.clone());
            }
            (Some(Value::Object(d)), Value::Object(s)) => merge(d, s),
            _ => {}
        }
    }
}

fn guard(v: &Value, kind: &str) -> Result<()> {
    for key in BLOCKED {
        ensure!(v.get(*key).is_none(), "节点设置了 {key}，会绕开本地链路，未导入");
    }
    fn local_file(key: &str, v: &Value) -> bool {
        match v {
            Value::String(s) => FILES.contains(&key) && !s.trim().is_empty() && !s.contains("-----BEGIN"),
            Value::Object(m) => m.iter().any(|(k, x)| local_file(k, x)),
            Value::Array(a) => a.iter().any(|x| local_file("", x)),
            _ => false,
        }
    }
    // WireGuard 顶层的 private-key 是密钥本身，不是文件。
    let mut top = v.as_object().into_iter().flatten().filter(|(k, _)| !(kind == "wireguard" && k.as_str() == "private-key"));
    ensure!(!top.any(|(k, x)| local_file(k, x)), "节点引用了本机的证书或密钥文件，未导入");
    // Mihomo 只认 SHA-256 十六进制指纹，写错会让整份配置无法加载。
    if let Some(fp) = v.get("fingerprint") {
        let hex = fp.as_str().map(|s| s.replace(':', "")).unwrap_or_default();
        ensure!(hex.len() == 64 && hex.bytes().all(|c| c.is_ascii_hexdigit()), "证书指纹须为 SHA-256 十六进制");
    }
    Ok(())
}

/// 粘贴支持单个映射、裸列表或订阅文档。显式协议的解析失败不能回退为 SOCKS5。
pub fn paste(text: &str) -> Result<Option<Vec<Value>>> {
    ensure!(text.len() <= 2 * 1024 * 1024, "粘贴内容超过 2 MiB");
    let first = text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).unwrap_or("");
    let yaml = first.starts_with('{') || first.strip_prefix('[').is_some_and(|s|s.trim_start().starts_with('{') || s.is_empty()) || first.starts_with("- ") || first == "---" || first.ends_with(':') || first.split_once(": ").is_some_and(|(k,_)| !k.is_empty() && k.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'-'||c==b'_'));
    if !yaml { return Ok(None); }
    let mut doc: serde_yaml_ng::Value = serde_yaml_ng::from_str(text).map_err(|_| anyhow::anyhow!("节点 YAML 格式无效"))?;
    doc.apply_merge().map_err(|_| anyhow::anyhow!("节点 YAML 的合并键无效"))?;
    let root: Value = serde_json::to_value(doc).map_err(|_| anyhow::anyhow!("节点 YAML 含无法读取的键或值"))?;
    let items = match root {
        Value::Array(a) => a,
        Value::Object(mut o) if o.contains_key("proxies") => match o.remove("proxies") {Some(Value::Array(a))=>a,Some(Value::Null)=>vec![],_=>bail!("proxies 必须为列表")},
        Value::Object(o) if o.contains_key("type") => vec![Value::Object(o)],
        Value::Object(o) if o.contains_key("proxy-providers") => bail!("YAML 只引用了外部节点集，没有 proxies 节点列表"),
        Value::Object(_) => bail!("YAML 中没有 proxies 节点列表"),
        _ => bail!("需要节点对象或列表"),
    };
    ensure!(!items.is_empty() && items.len()<=10000,"节点列表为空或过长");
    Ok(Some(items))
}

/// 整段 Base64 的订阅（v2rayN 等客户端的默认格式）。允许换行折行和 URL 安全字母表；
/// 解出的内容须含链接，否则按原文处理。
pub(crate) fn unwrap_base64(text: &str) -> Cow<'_, str> {
    if text.contains("://") {
        return Cow::Borrowed(text);
    }
    let compact: String = text.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    if compact.is_empty() {
        return Cow::Borrowed(text);
    }
    [&b64::STANDARD, &b64::STANDARD_NO_PAD, &b64::URL_SAFE, &b64::URL_SAFE_NO_PAD]
        .into_iter()
        .find_map(|e| e.decode(&compact).ok())
        .and_then(|b| String::from_utf8(b).ok())
        .filter(|s| s.contains("://"))
        .map(|s| Cow::Owned(s.trim_start_matches('\u{feff}').to_string()))
        .unwrap_or(Cow::Borrowed(text))
}

pub fn subscription(bytes: &[u8]) -> Result<(Vec<Node>,Vec<String>)> {
    let text=std::str::from_utf8(bytes).context("订阅须为 UTF-8 文本")?.trim_start_matches('\u{feff}');
    let head=text.trim_start().get(..15).unwrap_or(text.trim_start()).to_ascii_lowercase();
    ensure!(!head.starts_with("<!doctype") && !head.starts_with("<html"), "订阅地址返回的是网页，不是节点列表");
    let text=unwrap_base64(text);
    let (mut nodes,mut skipped)=(Vec::new(),Vec::new());
    let mut record=|i:usize,result:Result<Node>|->Result<()> {
        ensure!(nodes.len()+skipped.len()<10000,"订阅节点过多");
        match result { Ok(n)=>nodes.push(n), Err(e)=>skipped.push(format!("第 {} 项：{e}",i+1)) };Ok(())
    };
    if let Some(values)=paste(&text)? {for (i,v) in values.iter().enumerate(){record(i,Node::parse(v))?;}}
    else {
        for (i,l) in text.lines().enumerate(){
            let l=l.trim();
            // 与 Mihomo 一致，忽略不像链接的行（流量提示、注释等）。
            if l.is_empty() || l.starts_with('#') || !l.contains("://") {continue;}
            match super::links::parse(l) {
                Ok(values)=>for v in &values {record(i,Node::parse(v))?;},
                Err(e)=>record(i,Err(e))?,
            }
        }
    }
    ensure!(!nodes.is_empty(), "订阅没有可导入的节点：{}",skipped.first().map(String::as_str).unwrap_or("没有找到节点"));
    Ok((nodes,skipped))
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

#[cfg(test)]
// 显式路径：tests/mihomo_personal.rs 用 #[path] 引入本文件时，子模块按目录另行解析。
#[path = "nodes/tests.rs"]
mod tests;
