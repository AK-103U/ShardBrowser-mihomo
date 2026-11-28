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
const TYPES: &[&str] = &["anytls", "hysteria2", "ss", "trojan", "tuic", "vless", "vmess"];
pub fn supports(kind: &str) -> bool { TYPES.contains(&kind) || super::extra::KINDS.contains(&kind) }
pub fn protocol_error(kind: &str) -> String {
    match kind {
        "ssr"|"snell"|"hysteria"|"wireguard"|"shadowquic"|"gost-relay"|"ssh"|"mieru"|"sudoku"|"masque"|"trusttunnel"|"openvpn"|"tailscale"|"zerotier"|"easytier" => format!("已识别 {kind}，此版本尚未支持该节点格式"),
        "direct"|"dns"|"reject"|"rematch" => "内核策略不是可导入的代理节点".into(),
        _ => "无法识别代理协议".into(),
    }
}
const SESSIONS: &[(&str,&str)] = &[("idle-session-check-interval","idle_session_check_interval"),("idle-session-timeout","idle_session_timeout"),("min-idle-session","min_idle_session")];
impl Node {
    fn parse(v: &Value) -> Result<Self> {
        let raw = v["type"].as_str().context("节点缺少 type")?.to_ascii_lowercase();
        let kind = if raw=="hy2" {"hysteria2"} else {&raw};
        ensure!(supports(kind), "{}", protocol_error(kind));
        let port = if kind=="mieru" && v.get("port-range").is_some() {
            ensure!(v.get("port").is_none(),"Mieru 的 port 与 port-range 不能同时设置");
            range_start(&v["port-range"])?
        } else { scalar(&v["port"]).and_then(|s|s.parse().ok()).context("节点端口无效")? };
        let host=v["server"].as_str().context("节点缺少服务器地址")?;
        let params = if super::extra::KINDS.contains(&kind) { super::extra::params(kind,v)? } else { Self::params(v,kind).context("节点含不支持的选项或字段类型无效")? };
        let mut n = Self {id:String::new(),name:v["name"].as_str().unwrap_or(host).into(),kind:kind.into(),host:host.into(),port,username:String::new(),password:String::new(),country:String::new(),notes:String::new(),subscription:None,udp:v.get("udp").map(|v|v.as_bool().context("udp 必须为布尔值")).transpose()?,params};
        let emitted = n.outbound()?;
        if emitted["udp"]==false {ensure!(n.udp!=Some(true),"该节点版本不支持 UDP");n.udp=Some(false);}
        if TYPES.contains(&kind) {verify_fields(v,&emitted,kind)?;}
        Ok(n)
    }
    pub(crate) fn from_value(v:&Value)->Result<Self>{Self::parse(v)}
    fn params(v: &Value,kind:&str) -> Option<BTreeMap<String,String>> {
        let mut params = BTreeMap::new();
        if kind == "anytls" {
            for &(field,key) in SESSIONS { if let Some(v)=v.get(field){params.insert(key.into(),scalar(v)?);} }
        }
        if kind == "hysteria2" {
            for key in ["ports", "up", "down"] {
                if !v[key].is_null() { params.insert(key.into(), scalar(&v[key])?); }
            }
        }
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
        if let Some(val)=v.get("skip-cert-verify") {
            params.insert("skip_cert".into(), val.as_bool()?.to_string());
        }
        if let Some(a) = v["alpn"].as_array() {
            params.insert(
                "alpn".into(),
                a.iter()
                    .map(Value::as_str)
                    .collect::<Option<Vec<_>>>()?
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
        Some(params)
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
        let mut v = json!({"name":"selected","type":self.kind,"server":self.host,"port":self.port,"udp":self.udp.unwrap_or(true)});
        if super::extra::KINDS.contains(&self.kind.as_str()) {
            if self.kind=="mieru" && p.contains_key("port-range") {v.as_object_mut().unwrap().remove("port");}
            super::extra::emit(&self.kind,p,&mut v)?;return Ok(v);
        }
        let required: &[&str] = match self.kind.as_str() {
            "ss" => &["cipher", "password"],
            "vmess" | "vless" => &["uuid"],
            "tuic" => &["uuid", "password"],
            "hysteria2" | "trojan" | "anytls" => &["password"],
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
        if self.kind == "anytls" {for &(field,key) in SESSIONS { if let Some(n)=p.get(key).filter(|s|!s.is_empty()){v[field]=json!(n.parse::<u32>().context("AnyTLS 会话参数须为非负整数")?);} } }
        if self.kind == "hysteria2" {
            if let Some(ports) = p.get("ports").filter(|v| !v.is_empty()) {
                ensure!(ports.split(',').all(|part| {
                    let (a,b) = part.split_once('-').unwrap_or((part,part));
                    matches!((a.parse::<u16>(),b.parse::<u16>()),(Ok(a),Ok(b)) if a>0 && a<=b)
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
        ensure!(p.get("plugin").is_none_or(|s|s.is_empty()), "此版本未接入 SS 插件");
        if p.get("security")
            .is_some_and(|s| matches!(s.as_str(), "tls" | "reality"))
        {
            v["tls"] = json!(true);
        }
        if let Some(s)=p.get("skip_cert") {
            v["skip-cert-verify"] = json!(s.parse::<bool>().context("证书校验设置无效")?);
        }
        if let Some(s) = p.get("alpn").filter(|s|!s.trim().is_empty()) {
            v["alpn"] = json!(s.split(',').map(str::trim).collect::<Vec<_>>());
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

fn range_start(v:&Value)->Result<u16>{v.as_str().and_then(|s|s.split_once('-')).and_then(|(a,_)|a.parse::<u16>().ok()).filter(|p|*p>0).context("Mieru 端口范围无效")}

// 比较白名单转换的结果；未知字段、额外请求头或错误类型不能在保存时消失。
fn verify_fields(input:&Value, output:&Value, kind:&str)->Result<()> {
    fn preserved(a:&Value,b:&Value)->bool {
        match a {Value::Object(m)=>b.is_object() && m.iter().all(|(k,v)|b.get(k).is_some_and(|out|preserved(v,out))),
            Value::Number(_)|Value::String(_)=> a==b || (a.is_number()||b.is_number()) && scalar(a)==scalar(b), _=>a==b}
    }
    for (key,val) in input.as_object().context("节点须为对象")? {
        let k=key.as_str();
        let allowed=match k {
            "type"|"server"|"port"|"name"|"udp"=>true,
            "password"=>matches!(kind,"ss"|"trojan"|"hysteria2"|"anytls"|"tuic"),
            "uuid"=>matches!(kind,"vmess"|"vless"|"tuic"),
            "cipher"=>matches!(kind,"vmess"|"ss"),"alterId"=>kind=="vmess","flow"|"reality-opts"=>kind=="vless",
            "network"|"ws-opts"|"grpc-opts"=>matches!(kind,"vless"|"vmess"|"trojan"),
            "tls"=>matches!(kind,"vless"|"vmess"),
            "sni"|"servername"|"alpn"|"skip-cert-verify"=>kind!="ss",
            "client-fingerprint"=>matches!(kind,"anytls"|"vless"|"vmess"|"trojan"),
            "up"|"down"|"ports"|"obfs"|"obfs-password"=>kind=="hysteria2",
            "congestion-controller"=>kind=="tuic",
            _=>kind=="anytls" && SESSIONS.iter().any(|(f,_)|*f==k),
        };
        ensure!(allowed,"{kind} 含当前无法保留的节点选项");
        match k {
            "name" => {ensure!(val.is_string(),"节点名称须为文本");continue;},
            "type"=>continue,
            "tls" if val==false && output.get("tls").is_none()=>continue,
            _=>{}
        }
        let mapped=match k {"sni"|"servername" if matches!(kind,"vmess"|"vless")=>"servername", "servername"=>"sni",_=>k};
        ensure!(output.get(mapped).is_some_and(|out|preserved(val,out)),"{kind} 的 {k} 选项不能原样保留");
    }
    Ok(())
}

/// 粘贴支持单个映射、裸列表或订阅文档。显式协议的解析失败不能回退为 SOCKS5。
pub fn paste(text: &str) -> Result<Option<Vec<Value>>> {
    ensure!(text.len() <= 2 * 1024 * 1024, "粘贴内容超过 2 MiB");
    let first = text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).unwrap_or("");
    let yaml = first.starts_with('{') || first.strip_prefix('[').is_some_and(|s|s.trim_start().starts_with('{') || s.is_empty()) || first.starts_with("- ") || first == "---" || first.ends_with(':') || first.split_once(": ").is_some_and(|(k,_)| !k.is_empty() && k.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'-'));
    if !yaml { return Ok(None); }
    let root: Value = serde_yaml_ng::from_str(text).map_err(|_| anyhow::anyhow!("节点 YAML 格式无效"))?;
    let items = match root {
        Value::Array(a) => a,
        Value::Object(mut o) if o.contains_key("proxies") => match o.remove("proxies") {Some(Value::Array(a))=>a,_=>bail!("proxies 必须为列表")},
        row @ Value::Object(_) => vec![row],
        _ => bail!("需要节点对象或列表"),
    };
    ensure!(!items.is_empty() && items.len()<=10000,"节点列表为空或过长");
    Ok(Some(items))
}

pub fn subscription(bytes: &[u8]) -> Result<(Vec<Node>,Vec<String>)> {
    let text=std::str::from_utf8(bytes).context("订阅须为 UTF-8 文本")?.trim_start_matches('\u{feff}');
    let (mut nodes,mut skipped)=(Vec::new(),Vec::new());
    let mut record=|i:usize,result:Result<Node>|->Result<()> {
        ensure!(nodes.len()+skipped.len()<10000,"订阅节点过多");
        match result { Ok(n)=>nodes.push(n), Err(e)=>skipped.push(format!("第 {} 项：{e}",i+1)) };Ok(())
    };
    if let Some(values)=paste(text)? {for (i,v) in values.iter().enumerate(){record(i,Node::parse(v))?;}}
    else {for (i,l) in text.lines().enumerate(){let l=l.trim();if !l.is_empty() && !l.starts_with('#'){record(i,super::links::parse(l).and_then(|v|Node::parse(&v)))?;}}}
    ensure!(!nodes.is_empty(), "订阅没有可导入的节点：{}",skipped.first().map(String::as_str).unwrap_or("没有节点"));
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
