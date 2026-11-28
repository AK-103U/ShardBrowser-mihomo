//! 分享链接转换为 Mihomo 出站。
//!
//! 语义对齐 Mihomo v1.19.34 的 `common/convert/converter.go`：不认识的参数忽略，
//! 同名参数取第一个。另外接受 v2rayN、Shadowrocket、3x-ui 等常见的别名参数，
//! 例如 `peer`、`mport`、`pinnedPeerCertSha256`、`allowInsecure`。

use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose as b64, Engine};
use serde_json::{json, Map, Value};
use url::{Host, Url};

type Obj = Map<String, Value>;

#[cfg(test)]
// 显式路径：tests/mihomo_personal.rs 用 #[path] 引入本文件时，子模块按目录另行解析。
#[path = "links/tests.rs"]
mod tests;

/// 一行链接可能展开为多个节点（Mieru 的多端口链接）。
pub(crate) fn parse(line: &str) -> Result<Vec<Value>> {
    let line = line.trim();
    ensure!(
        line.len() <= 65536 && !line.chars().any(char::is_control),
        "节点链接过长或含控制字符"
    );
    let (scheme, body) = line.split_once("://").context("节点链接缺少协议")?;
    let scheme = scheme.to_ascii_lowercase();
    let one = match scheme.as_str() {
        "vmess" => vmess(body)?,
        "vless" => vless(&Link::split(body, false)?)?,
        "trojan" => trojan(&Link::split(body, false)?)?,
        "ss" => ss(body)?,
        "ssr" => ssr(body)?,
        "tuic" => tuic(&Link::split(body, false)?)?,
        "anytls" => anytls(&Link::split(body, false)?)?,
        "hysteria2" | "hy2" => hysteria2(&Link::split(body, true)?, false)?,
        "hysteria2+realm" | "hy2+realm" => hysteria2(&Link::split(body, true)?, true)?,
        "hysteria" => hysteria(&Link::split(body, true)?)?,
        "mierus" => return mieru(&Link::split(body, false)?),
        "socks" | "socks5" | "socks5h" | "http" | "https" => {
            bail!("普通 SOCKS5 或 HTTP 代理请在代理列表中单独添加")
        }
        _ => bail!("不支持的节点链接协议"),
    };
    Ok(vec![Value::Object(one)])
}

// ---------------------------------------------------------------- 链接拆分

/// 查询参数，保留顺序和重复项。
struct Query(Vec<(String, String)>);

impl Query {
    fn parse(s: &str) -> Self {
        Self(
            s.split('&')
                .filter(|p| !p.is_empty())
                .filter_map(|pair| {
                    let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                    let k = pct(k, true);
                    (!k.is_empty()).then(|| (k, pct(v, true)))
                })
                .collect(),
        )
    }
    fn raw(&self, key: &str) -> Option<&str> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
    /// 依次尝试别名，取第一个非空值。
    fn get(&self, keys: &[&str]) -> Option<&str> {
        keys.iter().find_map(|k| self.raw(k).filter(|v| !v.is_empty()))
    }
    fn all(&self, key: &str) -> Vec<&str> {
        self.0.iter().filter(|(k, _)| k == key).map(|(_, v)| v.as_str()).collect()
    }
    fn flag(&self, keys: &[&str]) -> Option<bool> {
        self.get(keys).and_then(truthy)
    }
}

struct Link {
    name: Option<String>,
    /// 用户信息中第一个冒号之前的部分。
    user: String,
    /// 第一个冒号之后的部分；没有冒号时为 `None`。
    pass: Option<String>,
    /// 整段用户信息。
    info: String,
    host: String,
    port: Option<u16>,
    /// HY2 地址里的跳端口，例如 `443,8443-8500`。
    hops: Option<String>,
    path: String,
    q: Query,
}

impl Link {
    fn split(body: &str, hops: bool) -> Result<Self> {
        let (body, fragment) = body.split_once('#').map_or((body, None), |(b, f)| (b, Some(f)));
        let (rest, query) = body.split_once('?').unwrap_or((body, ""));
        let (raw_info, rest) = rest.rsplit_once('@').unwrap_or(("", rest));
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        let mut hop = None;
        let normalized;
        let mut authority = authority;
        if hops && !authority.ends_with(']') {
            if let Some((host, ports)) = authority.rsplit_once(':').filter(|(_, p)| p.contains([',', '-'])) {
                let first = ports.split([',', '-']).next().unwrap_or_default();
                ensure!(!first.is_empty(), "HY2 跳端口格式无效");
                hop = Some(ports.to_string());
                normalized = format!("{host}:{first}");
                authority = &normalized;
            }
        }
        let (host, port) = endpoint(authority)?;
        let (user, pass) = raw_info.split_once(':').map_or((raw_info, None), |(u, p)| (u, Some(p)));
        Ok(Self {
            name: fragment.map(|f| pct(f, false).trim().to_string()).filter(|s| !s.is_empty()),
            user: pct(user, false),
            pass: pass.map(|p| pct(p, false)),
            info: pct(raw_info, false),
            host,
            port,
            hops: hop,
            path: pct(path, false),
            q: Query::parse(query),
        })
    }
    fn out(&self, kind: &str, default_port: Option<u16>) -> Result<Obj> {
        let port = self.port.or(default_port).context("节点缺少有效端口")?;
        Ok(head(kind, self.name.clone(), &self.host, port))
    }
}

fn head(kind: &str, name: Option<String>, host: &str, port: u16) -> Obj {
    let mut o = Obj::new();
    let name = name.unwrap_or_else(|| if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") });
    o.insert("name".into(), json!(name));
    o.insert("type".into(), json!(kind));
    o.insert("server".into(), json!(host));
    o.insert("port".into(), json!(port));
    o
}

/// 解析 `host[:port]`。端口缺失或为空时返回 `None`，由调用方决定默认值。
fn endpoint(s: &str) -> Result<(String, Option<u16>)> {
    let s = s.trim();
    ensure!(
        !s.is_empty() && !s.contains(['@', '/', '?', '#', '\\', '%']) && !s.chars().any(char::is_whitespace),
        "节点服务器地址无效"
    );
    // 裸 IPv6 地址（SSR、VMess JSON 中常见）补上方括号。
    let wrapped;
    let s = if s.parse::<std::net::Ipv6Addr>().is_ok() {
        wrapped = format!("[{s}]");
        wrapped.as_str()
    } else {
        s
    };
    let u = Url::parse(&format!("node://{s}")).map_err(|_| anyhow::anyhow!("节点服务器地址无效"))?;
    let host = match u.host().context("节点缺少服务器")? {
        Host::Ipv6(addr) => addr.to_string(),
        h => h.to_string(),
    };
    ensure!(!host.is_empty(), "节点缺少服务器");
    let port = if s.ends_with(':') { None } else { u.port() };
    ensure!(port != Some(0), "节点端口无效");
    Ok((host, port))
}

// ---------------------------------------------------------------- 各协议

fn vless(l: &Link) -> Result<Obj> {
    let mut o = v_share("vless", l)?;
    if let Some(flow) = l.q.get(&["flow"]) {
        o.insert("flow".into(), json!(flow.to_ascii_lowercase()));
    }
    if let Some(enc) = l.q.get(&["encryption"]).filter(|e| *e != "none") {
        o.insert("encryption".into(), json!(enc));
    }
    Ok(o)
}

/// Xray 的 VLESS / VMessAEAD 分享格式（XTLS/Xray-core#716）。
fn v_share(kind: &str, l: &Link) -> Result<Obj> {
    let q = &l.q;
    let mut o = l.out(kind, None)?;
    ensure!(!l.user.is_empty(), "节点链接缺少 UUID");
    o.insert("uuid".into(), json!(l.user));
    let security = q.get(&["security"]).unwrap_or_default().to_ascii_lowercase();
    if security.ends_with("tls") || security == "reality" {
        o.insert("tls".into(), json!(true));
        o.insert("client-fingerprint".into(), json!(q.get(&["fp"]).unwrap_or("chrome")));
        alpn(&mut o, q);
        if let Some(pin) = q.get(&["pcs"]).and_then(cert_pin) {
            o.insert("fingerprint".into(), json!(pin));
        }
    }
    set(&mut o, "servername", q.get(&["sni", "servername", "peer"]));
    insecure(&mut o, q);
    if let Some(pbk) = q.get(&["pbk", "publicKey"]) {
        let mut reality = json!({"public-key": pbk, "short-id": q.get(&["sid", "shortId"]).unwrap_or_default()});
        if let Some(b) = q.flag(&["support-x25519mlkem768"]) {
            reality["support-x25519mlkem768"] = json!(b);
        }
        o.insert("reality-opts".into(), reality);
    } else {
        ensure!(security != "reality", "Reality 链接缺少公钥");
    }
    match q.raw("packetEncoding") {
        Some("none") => {}
        Some("packet") => {
            o.insert("packet-addr".into(), json!(true));
        }
        _ => {
            o.insert("xudp".into(), json!(true));
        }
    }
    transport(&mut o, q, kind)?;
    Ok(o)
}

fn trojan(l: &Link) -> Result<Obj> {
    let q = &l.q;
    let mut o = l.out("trojan", None)?;
    ensure!(!l.info.is_empty(), "Trojan 缺少密码");
    o.insert("password".into(), json!(l.info));
    insecure(&mut o, q);
    set(&mut o, "sni", q.get(&["sni", "servername", "peer"]));
    alpn(&mut o, q);
    if q.get(&["type", "net"]).is_some() {
        transport(&mut o, q, "trojan")?;
    }
    o.insert("client-fingerprint".into(), json!(q.get(&["fp"]).unwrap_or("chrome")));
    if let Some(pin) = q.get(&["pcs"]).and_then(cert_pin) {
        o.insert("fingerprint".into(), json!(pin));
    }
    if let Some(pbk) = q.get(&["pbk"]) {
        o.insert("reality-opts".into(), json!({"public-key": pbk, "short-id": q.get(&["sid"]).unwrap_or_default()}));
    }
    Ok(o)
}

fn hysteria2(l: &Link, realm: bool) -> Result<Obj> {
    let q = &l.q;
    let mut o = l.out("hysteria2", Some(443))?;
    if let Some(ports) = l.hops.as_deref().or_else(|| q.get(&["mport", "ports"])) {
        o.insert("ports".into(), json!(ports));
    }
    set(&mut o, "obfs", q.get(&["obfs"]).filter(|s| *s != "none"));
    set(&mut o, "obfs-password", q.get(&["obfs-password", "obfs_password"]));
    set(&mut o, "sni", q.get(&["sni", "peer"]));
    insecure(&mut o, q);
    alpn(&mut o, q);
    if let Some(pin) = q.get(&["pinSHA256", "pinnedPeerCertSha256", "pcs"]).and_then(cert_pin) {
        o.insert("fingerprint".into(), json!(pin));
    }
    set(&mut o, "up", q.get(&["up", "upmbps"]));
    set(&mut o, "down", q.get(&["down", "downmbps"]));
    if realm {
        let server = if l.host.contains(':') { format!("[{}]", l.host) } else { l.host.clone() };
        let server = l.port.map_or(server.clone(), |p| format!("{server}:{p}"));
        let mut opts = json!({"enable": true, "server-url": format!("https://{server}")});
        if !l.info.is_empty() {
            opts["token"] = json!(l.info);
        }
        if !l.path.is_empty() {
            opts["realm-id"] = json!(l.path);
        }
        let stun: Vec<_> = q.all("stun").into_iter().filter(|s| !s.is_empty()).collect();
        if !stun.is_empty() {
            opts["stun-servers"] = json!(stun);
        }
        o.insert("realm-opts".into(), opts);
        set(&mut o, "password", q.get(&["auth"]));
    } else {
        ensure!(!l.info.is_empty(), "HY2 缺少密码");
        o.insert("password".into(), json!(l.info));
    }
    Ok(o)
}

fn hysteria(l: &Link) -> Result<Obj> {
    let q = &l.q;
    let mut o = l.out("hysteria", None)?;
    if let Some(ports) = l.hops.as_deref().or_else(|| q.get(&["mport", "ports"])) {
        o.insert("ports".into(), json!(ports));
    }
    set(&mut o, "sni", q.get(&["peer", "sni"]));
    // 规范写法是 obfs=xplus&obfsParam=密码；Mihomo 的 obfs 字段就是该密码。
    set(&mut o, "obfs", q.get(&["obfsParam"]).or_else(|| q.get(&["obfs"]).filter(|s| *s != "xplus" && *s != "none")));
    alpn(&mut o, q);
    set(&mut o, "auth-str", q.get(&["auth", "auth_str", "auth-str"]));
    set(&mut o, "protocol", q.get(&["protocol"]));
    set(&mut o, "up", q.get(&["up", "upmbps"]));
    set(&mut o, "down", q.get(&["down", "downmbps"]));
    insecure(&mut o, q);
    Ok(o)
}

fn tuic(l: &Link) -> Result<Obj> {
    let q = &l.q;
    let mut o = l.out("tuic", None)?;
    ensure!(!l.user.is_empty(), "TUIC 缺少凭据");
    match &l.pass {
        Some(p) => {
            o.insert("uuid".into(), json!(l.user));
            o.insert("password".into(), json!(p));
        }
        // TUIC v4 只有 token。
        None => {
            o.insert("token".into(), json!(l.user));
        }
    }
    set(&mut o, "congestion-controller", q.get(&["congestion_control", "congestion"]));
    alpn(&mut o, q);
    set(&mut o, "sni", q.get(&["sni", "peer"]));
    if q.flag(&["disable_sni"]) == Some(true) {
        o.insert("disable-sni".into(), json!(true));
    }
    set(&mut o, "udp-relay-mode", q.get(&["udp_relay_mode"]));
    if let Some(b) = q.flag(&["allow_insecure", "insecure", "allowInsecure"]) {
        o.insert("skip-cert-verify".into(), json!(b));
    }
    Ok(o)
}

fn anytls(l: &Link) -> Result<Obj> {
    let q = &l.q;
    let mut o = l.out("anytls", None)?;
    let password = l.pass.as_deref().unwrap_or(&l.user);
    ensure!(!password.is_empty(), "AnyTLS 缺少密码");
    o.insert("password".into(), json!(password));
    set(&mut o, "sni", q.get(&["sni", "peer"]));
    insecure(&mut o, q);
    alpn(&mut o, q);
    set(&mut o, "client-fingerprint", q.get(&["fp"]));
    if let Some(pin) = q.get(&["hpkp", "pcs"]).and_then(cert_pin) {
        o.insert("fingerprint".into(), json!(pin));
    }
    for key in ["idle-session-check-interval", "idle-session-timeout", "min-idle-session"] {
        if let Some(n) = q.get(&[key]).and_then(|s| s.parse::<u32>().ok()) {
            o.insert(key.into(), json!(n));
        }
    }
    Ok(o)
}

fn mieru(l: &Link) -> Result<Vec<Value>> {
    let q = &l.q;
    ensure!(!l.user.is_empty() && l.pass.as_deref().is_some_and(|p| !p.is_empty()), "Mieru 缺少用户名或密码");
    let ports = q.all("port");
    let protocols = q.all("protocol");
    ensure!(!ports.is_empty() && ports.len() == protocols.len(), "Mieru 链接的端口与协议不成对");
    let base = l.name.clone().or_else(|| q.get(&["profile"]).map(str::to_string)).unwrap_or_else(|| l.host.clone());
    let mut out = Vec::with_capacity(ports.len());
    for (port, protocol) in ports.into_iter().zip(protocols) {
        let name = format!("{base}:{port}/{protocol}");
        let mut o = if port.contains('-') {
            let mut o = head("mieru", Some(name), &l.host, 1);
            o.remove("port");
            o.insert("port-range".into(), json!(port));
            o
        } else {
            let p = port.parse::<u16>().ok().filter(|p| *p > 0).context("Mieru 端口无效")?;
            head("mieru", Some(name), &l.host, p)
        };
        o.insert("transport".into(), json!(protocol.to_ascii_uppercase()));
        o.insert("username".into(), json!(l.user));
        o.insert("password".into(), json!(l.pass));
        for key in ["multiplexing", "handshake-mode", "traffic-pattern"] {
            set(&mut o, key, q.get(&[key]));
        }
        out.push(Value::Object(o));
    }
    Ok(out)
}

fn ss(body: &str) -> Result<Obj> {
    let (body, fragment) = body.split_once('#').map_or((body, None), |(b, f)| (b, Some(f)));
    let name = fragment.map(|f| pct(f, false).trim().to_string()).filter(|s| !s.is_empty());
    let (core, query) = body.split_once('?').unwrap_or((body, ""));
    let core = core.trim_end_matches('/');
    let (info, addr, legacy) = match core.rsplit_once('@') {
        Some((u, a)) => (pct(u, false), a.to_string(), false),
        // 旧格式：整段 base64(method:password@host:port)
        None => {
            let plain = decode64(&pct(core, false)).context("SS 链接格式无效")?;
            let (u, a) = plain.rsplit_once('@').context("SS 链接格式无效")?;
            (u.to_string(), a.to_string(), true)
        }
    };
    let (host, port) = endpoint(&addr)?;
    let port = port.context("节点缺少有效端口")?;
    // SIP002 的用户信息可以是明文 method:password，也可以是 Base64。
    let creds = if legacy || info.contains(':') { info } else { decode64(&info).context("SS 凭据格式无效")? };
    let (cipher, password) = creds.split_once(':').context("SS 凭据格式无效")?;
    ensure!(!cipher.trim().is_empty() && !password.is_empty(), "SS 缺少加密方式或密码");
    let mut o = head("ss", name, &host, port);
    o.insert("cipher".into(), json!(cipher.trim().to_ascii_lowercase()));
    o.insert("password".into(), json!(password));
    let q = Query::parse(query);
    if q.flag(&["udp-over-tcp", "uot"]) == Some(true) {
        o.insert("udp-over-tcp".into(), json!(true));
    }
    if let Some(plugin) = q.get(&["plugin"]) {
        let mut parts = plugin.split(';').map(str::trim);
        let id = parts.next().unwrap_or_default().to_ascii_lowercase();
        let mut opts = Obj::new();
        let mut tls = false;
        for part in parts.filter(|p| !p.is_empty()) {
            match part.split_once('=') {
                Some((k, v)) => {
                    opts.insert(k.trim().to_string(), json!(v.trim()));
                }
                None if part == "tls" => tls = true,
                None => {}
            }
        }
        let text = |keys: &[&str]| keys.iter().find_map(|k| opts.get(*k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string));
        if id.contains("obfs") {
            o.insert("plugin".into(), json!("obfs"));
            let mut po = json!({"mode": text(&["obfs", "mode"]).unwrap_or_else(|| "http".into())});
            if let Some(h) = text(&["obfs-host", "host"]) {
                po["host"] = json!(h);
            }
            o.insert("plugin-opts".into(), po);
        } else if id.contains("v2ray-plugin") {
            o.insert("plugin".into(), json!("v2ray-plugin"));
            let mut po = json!({"mode": text(&["mode", "obfs"]).unwrap_or_else(|| "websocket".into()), "tls": tls || text(&["tls"]).as_deref().and_then(truthy) == Some(true)});
            if let Some(h) = text(&["host", "obfs-host"]) {
                po["host"] = json!(h);
            }
            if let Some(p) = text(&["path"]) {
                po["path"] = json!(p);
            }
            if text(&["mux"]).as_deref().and_then(truthy) == Some(true) {
                po["mux"] = json!(true);
            }
            o.insert("plugin-opts".into(), po);
        } else if !id.is_empty() && id != "none" {
            bail!("不支持此 SS 插件");
        }
    }
    Ok(o)
}

/// `ssr://base64(host:port:protocol:method:obfs:base64pass/?obfsparam=..&protoparam=..&remarks=..)`
fn ssr(body: &str) -> Result<Obj> {
    let plain = decode64(body.trim()).context("SSR 链接的 Base64 载荷无效")?;
    let (before, after) = plain.split_once("/?").or_else(|| plain.split_once('?')).unwrap_or((plain.trim_end_matches('/'), ""));
    // 从右往左拆，主机可以是裸 IPv6。
    let mut parts = before.rsplitn(6, ':');
    let (pass, obfs, method, protocol, port, host) = (
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
        parts.next().context("SSR 链接格式无效")?,
    );
    let (host, _) = endpoint(host)?;
    let port = port.parse::<u16>().ok().filter(|p| *p > 0).context("节点端口无效")?;
    let password = b64url(pass).context("SSR 密码编码无效")?;
    ensure!(!password.is_empty(), "SSR 缺少密码");
    let mut fields = Obj::new();
    for pair in after.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if let Some(s) = b64url(v) {
            fields.entry(k.to_string()).or_insert(json!(s));
        }
    }
    let text = |k: &str| fields.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
    let mut o = head("ssr", text("remarks"), &host, port);
    o.insert("cipher".into(), json!(method));
    o.insert("password".into(), json!(password));
    o.insert("obfs".into(), json!(obfs));
    o.insert("protocol".into(), json!(protocol));
    set(&mut o, "obfs-param", text("obfsparam").as_deref());
    set(&mut o, "protocol-param", text("protoparam").as_deref());
    Ok(o)
}

/// v2rayN 的 `vmess://base64(json)`，否则按 Xray 的 VMessAEAD 链接处理。
fn vmess(body: &str) -> Result<Obj> {
    let (payload, fragment) = body.split_once('#').map_or((body, None), |(b, f)| (b, Some(f)));
    if let Some(j) = decode64(&pct(payload.trim(), false)).and_then(|s| serde_json::from_str::<Obj>(&s).ok()) {
        let name = fragment.map(|f| pct(f, false).trim().to_string()).filter(|s| !s.is_empty());
        return vmess_json(&j, name);
    }
    let l = Link::split(body, false).map_err(|_| anyhow::anyhow!("VMess 链接格式无效"))?;
    let mut o = v_share("vmess", &l)?;
    o.insert("alterId".into(), json!(0));
    o.insert("cipher".into(), json!(l.q.get(&["encryption"]).unwrap_or("auto")));
    Ok(o)
}

fn vmess_json(j: &Obj, fragment: Option<String>) -> Result<Obj> {
    let text = |k: &str| j.get(k).and_then(super::nodes::scalar).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let (host, _) = endpoint(&text("add").context("VMess 缺少服务器")?)?;
    let port = text("port").and_then(|p| p.parse::<u16>().ok()).filter(|p| *p > 0).context("VMess 端口无效")?;
    let uuid = text("id").context("VMess 缺少 UUID")?;
    let mut o = head("vmess", text("ps").or(fragment), &host, port);
    o.insert("uuid".into(), json!(uuid));
    o.insert("alterId".into(), json!(text("aid").and_then(|a| a.parse::<u16>().ok()).unwrap_or(0)));
    o.insert("cipher".into(), json!(text("scy").unwrap_or_else(|| "auto".into())));
    o.insert("xudp".into(), json!(true));
    let mut network = text("net").unwrap_or_else(|| "tcp".into()).to_ascii_lowercase();
    let header = text("type").unwrap_or_default().to_ascii_lowercase();
    if network == "tcp" && header == "http" {
        network = "http".into();
    } else if network == "http" {
        network = "h2".into();
    }
    let host_header = text("host");
    let path = text("path");
    match network.as_str() {
        "tcp" => {}
        "http" => http_opts(&mut o, path.as_deref(), host_header.as_deref(), None),
        "h2" => h2_opts(&mut o, path.as_deref(), host_header.as_deref()),
        "ws" | "httpupgrade" => {
            ws_opts(&mut o, path.as_deref(), host_header.as_deref(), network == "httpupgrade", None, None)?;
            network = "ws".into();
        }
        "grpc" => {
            if let Some(service) = path {
                o.insert("grpc-opts".into(), json!({"grpc-service-name": service}));
            }
        }
        _ => bail!("此节点传输方式不受支持"),
    }
    o.insert("network".into(), json!(network));
    if text("tls").is_some_and(|t| t.to_ascii_lowercase().ends_with("tls")) {
        o.insert("tls".into(), json!(true));
        set(&mut o, "client-fingerprint", text("fp").as_deref());
    }
    if let Some(a) = text("alpn") {
        let parts: Vec<_> = a.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        if !parts.is_empty() {
            o.insert("alpn".into(), json!(parts));
        }
    }
    set(&mut o, "servername", text("sni").as_deref());
    if ["allowInsecure", "insecure", "skip-cert-verify"].iter().any(|k| text(k).as_deref().and_then(truthy) == Some(true)) {
        o.insert("skip-cert-verify".into(), json!(true));
    }
    Ok(o)
}

// ---------------------------------------------------------------- 传输层

fn transport(o: &mut Obj, q: &Query, kind: &str) -> Result<()> {
    let mut network = q.get(&["type", "net"]).unwrap_or("tcp").to_ascii_lowercase();
    let header = q.get(&["headerType"]).unwrap_or_default().to_ascii_lowercase();
    if network == "tcp" && header == "http" {
        network = "http".into();
    } else if network == "http" {
        network = "h2".into();
    } else if network == "splithttp" {
        network = "xhttp".into();
    }
    let allowed: &[&str] = match kind {
        "vless" => &["tcp", "http", "h2", "ws", "httpupgrade", "grpc", "xhttp"],
        "vmess" => &["tcp", "http", "h2", "ws", "httpupgrade", "grpc"],
        _ => &["tcp", "ws", "httpupgrade", "grpc"],
    };
    ensure!(allowed.contains(&network.as_str()), "此节点传输方式不受支持");
    let host = q.get(&["host"]);
    let path = q.get(&["path"]);
    match network.as_str() {
        "http" => http_opts(o, path, host, q.get(&["method"])),
        "h2" => h2_opts(o, path, host),
        "ws" | "httpupgrade" => {
            ws_opts(o, path, host, network == "httpupgrade", q.get(&["ed"]), q.get(&["eh"]))?;
            network = "ws".into();
        }
        "grpc" => {
            if let Some(service) = q.get(&["serviceName", "service_name"]) {
                o.insert("grpc-opts".into(), json!({"grpc-service-name": service}));
            }
        }
        "xhttp" => {
            let mut x = Obj::new();
            set(&mut x, "path", path);
            set(&mut x, "host", host);
            set(&mut x, "mode", q.get(&["mode"]));
            if let Some(extra) = q.get(&["extra"]).and_then(|e| serde_json::from_str::<Obj>(e).ok()) {
                xhttp_extra(&extra, &mut x);
            }
            o.insert("xhttp-opts".into(), Value::Object(x));
        }
        _ => {}
    }
    o.insert("network".into(), json!(network));
    Ok(())
}

fn http_opts(o: &mut Obj, path: Option<&str>, host: Option<&str>, method: Option<&str>) {
    let mut h = json!({"path": [path.unwrap_or("/")]});
    if let Some(host) = host {
        h["headers"] = json!({"Host": [host]});
    }
    if let Some(m) = method {
        h["method"] = json!(m);
    }
    o.insert("http-opts".into(), h);
}

fn h2_opts(o: &mut Obj, path: Option<&str>, host: Option<&str>) {
    let mut h = json!({"path": path.unwrap_or("/")});
    if let Some(host) = host {
        h["host"] = json!([host]);
    }
    o.insert("h2-opts".into(), h);
}

/// WebSocket 与 HTTPUpgrade。早期数据既可以是 `ed` 参数，也可以写在路径里（`/path?ed=2048`）。
fn ws_opts(o: &mut Obj, path: Option<&str>, host: Option<&str>, upgrade: bool, ed: Option<&str>, eh: Option<&str>) -> Result<()> {
    let mut ws = Obj::new();
    let mut ed = ed.map(|e| e.parse::<u32>().map_err(|_| anyhow::anyhow!("WebSocket 早期数据长度无效"))).transpose()?;
    let mut eh = eh.map(str::to_string);
    let mut path = path.map(str::to_string);
    if let Some((p, qs)) = path.as_deref().and_then(|p| p.split_once('?')).map(|(a, b)| (a.to_string(), b.to_string())) {
        let inner = Query::parse(&qs);
        if let Some(n) = inner.get(&["ed"]).and_then(|s| s.parse::<u32>().ok()) {
            ed = ed.or(Some(n));
            let rest: Vec<_> = qs.split('&').filter(|kv| kv.split_once('=').map_or(*kv, |(k, _)| k) != "ed").collect();
            path = Some(if rest.is_empty() { p } else { format!("{p}?{}", rest.join("&")) });
        }
        eh = eh.or_else(|| inner.get(&["eh"]).map(str::to_string));
    }
    set(&mut ws, "path", path.as_deref());
    if let Some(h) = host {
        ws.insert("headers".into(), json!({"Host": h}));
    }
    if upgrade {
        ws.insert("v2ray-http-upgrade".into(), json!(true));
    }
    if let Some(n) = ed.filter(|n| *n > 0) {
        if upgrade {
            ws.insert("v2ray-http-upgrade-fast-open".into(), json!(true));
        } else {
            ws.insert("max-early-data".into(), json!(n));
            ws.insert("early-data-header-name".into(), json!("Sec-WebSocket-Protocol"));
        }
    }
    set(&mut ws, "early-data-header-name", eh.as_deref());
    if !ws.is_empty() {
        o.insert("ws-opts".into(), Value::Object(ws));
    }
    Ok(())
}

const XHTTP_TEXT: &[(&[&str], &str)] = &[
    (&["xPaddingBytes"], "x-padding-bytes"),
    (&["xPaddingKey"], "x-padding-key"),
    (&["xPaddingHeader"], "x-padding-header"),
    (&["xPaddingPlacement"], "x-padding-placement"),
    (&["xPaddingMethod"], "x-padding-method"),
    (&["uplinkHTTPMethod"], "uplink-http-method"),
    (&["sessionIDPlacement", "sessionPlacement"], "session-placement"),
    (&["sessionIDKey", "sessionKey"], "session-key"),
    (&["sessionIDTable"], "session-table"),
    (&["seqPlacement"], "seq-placement"),
    (&["seqKey"], "seq-key"),
    (&["uplinkDataPlacement"], "uplink-data-placement"),
    (&["uplinkDataKey"], "uplink-data-key"),
];

/// Xray 的 XHTTP `extra` JSON 转为 Mihomo 的 xhttp-opts（对应 Mihomo 的 parseXHTTPExtra）。
fn xhttp_extra(extra: &Obj, opts: &mut Obj) {
    let s = |m: &Obj, k: &str| m.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
    let n = |m: &Obj, k: &str| m.get(k).and_then(Value::as_f64).map(|f| f as i64);
    if let Some(h) = extra.get("headers").and_then(Value::as_object).filter(|h| !h.is_empty()) {
        opts.insert("headers".into(), Value::Object(h.clone()));
    }
    if extra.get("noGRPCHeader") == Some(&json!(true)) {
        opts.insert("no-grpc-header".into(), json!(true));
    }
    if let Some(b) = extra.get("xPaddingObfsMode").and_then(Value::as_bool) {
        opts.insert("x-padding-obfs-mode".into(), json!(b));
    }
    for &(keys, dst) in XHTTP_TEXT {
        if let Some(v) = keys.iter().find_map(|k| s(extra, k)) {
            opts.insert(dst.into(), json!(v));
        }
    }
    if let Some(v) = s(extra, "sessionIDLength").or_else(|| n(extra, "sessionIDLength").map(|n| n.to_string())) {
        opts.insert("session-length".into(), json!(v));
    }
    for (src, dst) in [
        ("uplinkChunkSize", "uplink-chunk-size"),
        ("scMaxEachPostBytes", "sc-max-each-post-bytes"),
        ("scMinPostsIntervalMs", "sc-min-posts-interval-ms"),
    ] {
        if let Some(v) = n(extra, src) {
            opts.insert(dst.into(), json!(v));
        }
    }
    let reuse = |x: &Obj| {
        let mut r = Obj::new();
        for (src, dst) in [
            ("maxConnections", "max-connections"),
            ("maxConcurrency", "max-concurrency"),
            ("cMaxReuseTimes", "c-max-reuse-times"),
            ("hMaxRequestTimes", "h-max-request-times"),
            ("hMaxReusableSecs", "h-max-reusable-secs"),
        ] {
            if let Some(v) = s(x, src).or_else(|| n(x, src).map(|n| n.to_string())) {
                r.insert(dst.into(), json!(v));
            }
        }
        if let Some(v) = n(x, "hKeepAlivePeriod") {
            r.insert("h-keep-alive-period".into(), json!(v));
        }
        r
    };
    if let Some(r) = extra.get("xmux").and_then(Value::as_object).map(reuse).filter(|r| !r.is_empty()) {
        opts.insert("reuse-settings".into(), Value::Object(r));
    }
    let Some(ds) = extra.get("downloadSettings").and_then(Value::as_object) else { return };
    let mut d = Obj::new();
    set(&mut d, "server", s(ds, "address").as_deref());
    if let Some(p) = n(ds, "port") {
        d.insert("port".into(), json!(p));
    }
    let security = s(ds, "security").unwrap_or_default().to_ascii_lowercase();
    if security == "tls" || security == "reality" {
        d.insert("tls".into(), json!(true));
        if let Some(t) = ds.get("tlsSettings").and_then(Value::as_object) {
            set(&mut d, "servername", s(t, "serverName").as_deref());
            set(&mut d, "client-fingerprint", s(t, "fingerprint").as_deref());
            let alpn: Vec<_> = t.get("alpn").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
            if !alpn.is_empty() {
                d.insert("alpn".into(), json!(alpn));
            }
            if t.get("allowInsecure") == Some(&json!(true)) {
                d.insert("skip-cert-verify".into(), json!(true));
            }
        }
        if security == "reality" {
            if let Some(r) = ds.get("realitySettings").and_then(Value::as_object) {
                let mut ro = Obj::new();
                set(&mut ro, "public-key", s(r, "publicKey").as_deref());
                set(&mut ro, "short-id", s(r, "shortId").as_deref());
                if !ro.is_empty() {
                    d.insert("reality-opts".into(), Value::Object(ro));
                }
            }
        }
    }
    if let Some(x) = ds.get("xhttpSettings").and_then(Value::as_object) {
        set(&mut d, "path", s(x, "path").as_deref());
        set(&mut d, "host", s(x, "host").as_deref());
        if let Some(h) = x.get("headers").and_then(Value::as_object).filter(|h| !h.is_empty()) {
            d.insert("headers".into(), Value::Object(h.clone()));
        }
        if let Some(r) = x.get("extra").and_then(|e| e.get("xmux")).and_then(Value::as_object).map(reuse).filter(|r| !r.is_empty()) {
            d.insert("reuse-settings".into(), Value::Object(r));
        }
    }
    if !d.is_empty() {
        opts.insert("download-settings".into(), Value::Object(d));
    }
}

// ---------------------------------------------------------------- 小工具

fn set(o: &mut Obj, key: &str, v: Option<&str>) {
    if let Some(s) = v.filter(|s| !s.is_empty()) {
        o.insert(key.into(), json!(s));
    }
}

fn alpn(o: &mut Obj, q: &Query) {
    if let Some(a) = q.get(&["alpn"]) {
        let parts: Vec<_> = a.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        if !parts.is_empty() {
            o.insert("alpn".into(), json!(parts));
        }
    }
}

fn insecure(o: &mut Obj, q: &Query) {
    if let Some(b) = q.flag(&["insecure", "allowInsecure", "allow_insecure", "skip-cert-verify"]) {
        o.insert("skip-cert-verify".into(), json!(b));
    }
}

fn truthy(s: &str) -> Option<bool> {
    match s.trim().to_ascii_lowercase().as_str() {
        "1" | "t" | "true" | "yes" | "on" => Some(true),
        "0" | "f" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

/// 证书 SHA-256 指纹。Mihomo 只认十六进制；Xray 的 `pinnedPeerCertSha256` 常用 Base64。
/// 格式不对时忽略，交给 `skip-cert-verify` 等其他参数决定。
fn cert_pin(s: &str) -> Option<String> {
    let first = s.split(',').map(str::trim).find(|x| !x.is_empty())?;
    let hex: String = first.chars().filter(|c| *c != ':').collect();
    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(hex.to_ascii_lowercase());
    }
    let raw = [&b64::STANDARD, &b64::STANDARD_NO_PAD, &b64::URL_SAFE, &b64::URL_SAFE_NO_PAD]
        .into_iter()
        .find_map(|e| e.decode(first).ok())?;
    (raw.len() == 32).then(|| raw.iter().map(|b| format!("{b:02x}")).collect())
}

/// 百分号解码，`plus` 时把 `+` 当作空格（与 Go 的 `url.ParseQuery` 相同）。
/// 编码无效或解出控制字符时保留原文。
fn pct(s: &str, plus: bool) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(if plus && c == b'+' { b' ' } else { c });
        i += 1;
    }
    match String::from_utf8(out) {
        Ok(t) if !t.chars().any(char::is_control) => t,
        _ => s.to_string(),
    }
}

/// 依次尝试标准、无填充、URL 安全字母表；结果须为 UTF-8。
fn decode64(s: &str) -> Option<String> {
    let compact: String = s.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    if compact.is_empty() {
        return None;
    }
    [&b64::STANDARD, &b64::STANDARD_NO_PAD, &b64::URL_SAFE, &b64::URL_SAFE_NO_PAD]
        .into_iter()
        .find_map(|e| e.decode(&compact).ok())
        .and_then(|b| String::from_utf8(b).ok())
}

/// SSR 字段用 URL 安全 Base64，常省略填充，也有人用标准字母表。
fn b64url(s: &str) -> Option<String> {
    decode64(&s.replace('-', "+").replace('_', "/").trim_end_matches('=').to_string())
}
