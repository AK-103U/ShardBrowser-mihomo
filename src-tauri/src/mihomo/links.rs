use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose as b64, Engine};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use url::{Host, Url};

type Fields = BTreeMap<String, String>;

#[cfg(test)]
mod tests {
    use super::*;
    const UUID: &str = "2f6247e7-8149-47d9-b7e5-73cf37b74657";

    #[test]
    fn supported_families_and_decoded_fields() {
        let vm=b64::STANDARD.encode(json!({"v":"2","ps":"VM","add":"localhost","port":443,"id":UUID,"aid":0,"net":"ws","path":"/a","host":"test.invalid","tls":"tls","sni":"test.invalid"}).to_string());
        let ss = b64::URL_SAFE_NO_PAD.encode("aes-128-gcm:fixture%40+@");
        let ss_old = b64::STANDARD.encode("aes-128-gcm:fixture%40+@@localhost:8388");
        for (link,kind,fields) in [
            ("anytls://demo%2B%40@[::1]:443/?insecure=1&sni=test.invalid&min-idle-session=2#%E6%B5%8B%E8%AF%95".into(),"anytls",vec![("/name",json!("测试")),("/password",json!("demo+@")),("/server",json!("::1")),("/min-idle-session",json!(2)),("/skip-cert-verify",json!(true))]),
            ("hy2://fixture@localhost:23001-24000?sni=test.invalid&up=1000&down=1000&insecure=true".into(),"hysteria2",vec![("/ports",json!("23001-24000")),("/port",json!(23001)),("/up",json!("1000")),("/down",json!("1000"))]),
            ("hysteria2://raw+plus@localhost".into(),"hysteria2",vec![("/password",json!("raw+plus")),("/port",json!(443))]),
            (format!("vless://{UUID}@localhost:443?type=grpc&serviceName=testing&security=tls"),"vless",vec![("/uuid",json!(UUID)),("/grpc-opts/grpc-service-name",json!("testing")),("/tls",json!(true))]),
            (format!("vmess://{vm}"),"vmess",vec![("/uuid",json!(UUID)),("/ws-opts/headers/Host",json!("test.invalid")),("/ws-opts/path",json!("/a"))]),
            ("trojan://fixture%23%3A@localhost:8443?type=ws&path=%2Fa&security=tls".into(),"trojan",vec![("/password",json!("fixture#:")),("/ws-opts/path",json!("/a"))]),
            (format!("ss://{ss}@localhost:8388#ss"),"ss",vec![("/cipher",json!("aes-128-gcm")),("/password",json!("fixture%40+@"))]),
            (format!("ss://{ss_old}"),"ss",vec![("/password",json!("fixture%40+@")),("/server",json!("localhost"))]),
            (format!("tuic://{UUID}:%2B%3A@localhost:443?congestion_control=bbr&alpn=h3,h2"),"tuic",vec![("/password",json!("+:")),("/congestion-controller",json!("bbr")),("/alpn",json!(["h3","h2"]))]),
        ] {
            let v=parse(&link).unwrap(); assert_eq!(v["type"],kind);
            for (path,want) in fields {assert_eq!(v.pointer(path),Some(&want),"{kind}: {path}");}
        }
    }

    #[test]
    fn anytls_preserves_session_options_and_decodes_password_once() {
        let out = parse("anytls://fixture+%25%2540%40@[::1]:443/?sni=edge.invalid&alpn=h2,http%2F1.1&idle-session-check-interval=15&idle-session-timeout=45&min-idle-session=3").unwrap();
        assert_eq!(out["password"], "fixture+%%40@");
        assert_eq!(out["sni"], "edge.invalid");
        assert_eq!(out["alpn"], json!(["h2", "http/1.1"]));
        assert_eq!(out["idle-session-check-interval"], 15);
        assert_eq!(out["idle-session-timeout"], 45);
        assert_eq!(out["min-idle-session"], 3);
        assert!(out.get("skip-cert-verify").is_none());
    }

    #[test]
    fn hysteria2_query_ports_keep_the_base_port() {
        for key in ["mport", "ports"] {
            let out = parse(&format!("hy2://fixture@[::1]:443?{key}=4000-4100%2C8443")).unwrap();
            assert_eq!(out["server"], "::1");
            assert_eq!(out["port"], 443);
            assert_eq!(out["ports"], "4000-4100,8443");
        }
    }

    #[test]
    fn rejects_invalid_without_echoing_source() {
        for text in [
            "anytls://private-marker@localhost:0",
            "anytls://private-marker@localhost:443?insecure=1&insecure=0",
            "hy2://private-marker@localhost:0-53",
            "hy2://private-marker@localhost?ports=4100-4000",
            "hy2://private-marker@localhost?mport=0",
            "hy2://private-marker@localhost?mport=",
            "hy2://private-marker@localhost:443-444?ports=8443",
            "hy2://private-marker@localhost?pinSHA256=x",
            "tuic://private-marker@localhost:443",
            "ss://private-marker@localhost:9",
            "trojan://private-marker@localhost:443?type=kcp",
            "anytls://private-marker%ZZ@localhost:443",
            "vmess://private-marker",
            "other://private-marker@localhost:443",
        ] {
            let error = parse(text).unwrap_err().to_string();
            assert!(!error.contains("private-marker"));
        }
    }
}

fn convert(
    scheme: &str,
    user: &str,
    legacy: bool,
    ports: Option<&str>,
    q: &mut Fields,
    out: &mut Value,
) -> Result<()> {
    match scheme {
        "ss" => {
            let s = if legacy {
                user.to_string()
            } else {
                let s = unescape(user)?;
                if s.contains(':') {
                    s
                } else {
                    decode64(&s)?
                }
            };
            let (c, p) = s.split_once(':').context("SS 凭据格式无效")?;
            ensure!(!c.is_empty() && !p.is_empty(), "SS 缺少加密方式或密码");
            out["cipher"] = json!(c);
            out["password"] = json!(p);
        }
        "tuic" => {
            let (uid, pw) = user
                .split_once(':')
                .context("仅支持带 UUID 和密码的 TUIC v5 链接")?;
            ensure!(
                uuid::Uuid::parse_str(uid).is_ok() && !pw.is_empty(),
                "TUIC 凭据无效"
            );
            out["uuid"] = json!(uid);
            out["password"] = json!(unescape(pw)?);
            move_str(q, out, "congestion_control", "congestion-controller");
            tls(out, q, "sni")?;
        }
        "vless" => {
            ensure!(uuid::Uuid::parse_str(user).is_ok(), "VLESS UUID 无效");
            out["uuid"] = json!(user);
            ensure!(
                q.remove("encryption").is_none_or(|s| s == "none"),
                "不支持此 VLESS 加密参数"
            );
            move_str(q, out, "flow", "flow");
            transport(out, q)?;
            match q.remove("security").as_deref() {
                None | Some("none") => {}
                Some("tls") => out["tls"] = json!(true),
                Some("reality") => {
                    out["tls"] = json!(true);
                    out["reality-opts"]["public-key"] = json!(q
                        .remove("pbk")
                        .filter(|s| !s.is_empty())
                        .context("Reality 缺少公钥")?);
                    if let Some(s) = q.remove("sid") {
                        out["reality-opts"]["short-id"] = json!(s);
                    }
                }
                _ => bail!("不支持此 VLESS 安全模式"),
            }
            tls(out, q, "servername")?;
        }
        "trojan" => {
            out["password"] = json!(unescape(user)?);
            ensure!(
                q.remove("security").is_none_or(|s| s == "tls"),
                "不支持此 Trojan 安全模式"
            );
            transport(out, q)?;
            tls(out, q, "sni")?;
        }
        "anytls" => {
            let pw = user.split_once(':').map_or(user, |(_, p)| p);
            ensure!(!pw.is_empty(), "AnyTLS 缺少密码");
            out["password"] = json!(unescape(pw)?);
            tls(out, q, "sni")?;
            for key in [
                "idle-session-check-interval",
                "idle-session-timeout",
                "min-idle-session",
            ] {
                if let Some(v) = q.remove(key) {
                    out[key] = json!(v
                        .parse::<u32>()
                        .map_err(|_| anyhow::anyhow!("AnyTLS 会话参数无效"))?);
                }
            }
        }
        "hysteria2" => {
            out["password"] = json!(unescape(user)?);
            if let Some(v) = ports {
                out["ports"] = json!(v);
            }
            for key in ["ports", "mport"] {
                if let Some(s) = q.remove(key) {
                    ensure!(out["ports"].is_null(), "HY2 跳端口参数重复");
                    first_hopping_port(&s)?;
                    out["ports"] = json!(s);
                }
            }
            for k in ["up", "down", "obfs", "obfs-password"] {
                move_str(q, out, k, k);
            }
            tls(out, q, "sni")?;
        }
        _ => unreachable!(),
    }
    Ok(())
}

fn vmess(payload: &str, fragment: Option<&str>) -> Result<Value> {
    let raw = decode64(payload)?;
    let fields: serde_json::Map<String, Value> =
        serde_json::from_str(&raw).map_err(|_| anyhow::anyhow!("VMess JSON 格式无效"))?;
    let mut f = Fields::new();
    for (k, val) in fields {
        let v = match val {
            Value::String(s) => s,
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => b.to_string(),
            _ => bail!("VMess 字段类型无效"),
        };
        if !v.is_empty() {
            f.insert(k, v);
        }
    }
    let server = f.remove("add").context("VMess 缺少服务器")?;
    let p = port(&f.remove("port").context("VMess 缺少端口")?)?;
    let endpoint = if server.parse::<std::net::Ipv6Addr>().is_ok() {
        format!("[{server}]:{p}")
    } else {
        format!("{server}:{p}")
    };
    let (server, _) = host_and_port(&endpoint, None)?;
    let ps = f
        .remove("ps")
        .or_else(|| fragment.map(str::to_owned))
        .unwrap_or_else(|| server.clone());
    let uid = f.remove("id").context("VMess 缺少 UUID")?;
    ensure!(uuid::Uuid::parse_str(&uid).is_ok(), "VMess UUID 无效");
    let mut out = json!({"type":"vmess","name":ps,"server":server,"port":p,"uuid":uid});
    ensure!(
        f.remove("v").is_none_or(|s| s == "2"),
        "不支持此 VMess 分享版本"
    );
    out["alterId"] = json!(f
        .remove("aid")
        .as_deref()
        .unwrap_or("0")
        .parse::<u16>()
        .map_err(|_| anyhow::anyhow!("VMess alterId 无效"))?);
    out["cipher"] = json!(f.remove("scy").unwrap_or_else(|| "auto".into()));
    ensure!(
        f.remove("type").is_none_or(|s| s == "none"),
        "不支持此 VMess 传输头类型"
    );
    let n = f.remove("net").unwrap_or_else(|| "tcp".into());
    if n == "grpc" {
        if let Some(s) = f.remove("path") {
            f.insert("serviceName".into(), s);
        }
    }
    f.insert("type".into(), n);
    transport(&mut out, &mut f)?;
    match f.remove("tls").as_deref() {
        Some("tls") => {
            out["tls"] = json!(true);
        }
        None | Some("none") => {}
        _ => bail!("VMess TLS 模式不受支持"),
    }
    tls(&mut out, &mut f, "servername")?;
    ensure!(f.is_empty(), "VMess 含不支持的字段");
    Ok(out)
}

pub(crate) fn parse(line: &str) -> Result<Value> {
    let line = line.trim();
    ensure!(
        line.len() <= 65536 && !line.chars().any(char::is_control),
        "节点链接过长或含控制字符"
    );
    let (scheme, body) = line.split_once("://").context("节点链接缺少协议")?;
    let scheme = scheme.to_ascii_lowercase();
    let scheme = match scheme.as_str() {
        "hy2" => "hysteria2",
        v => v,
    };
    let (body, fragment) = body
        .split_once('#')
        .map_or((body, None), |(b, n)| (b, Some(n)));
    let name = fragment
        .map(unescape)
        .transpose()?
        .filter(|s| !s.is_empty());
    if scheme == "vmess" {
        return vmess(body, name.as_deref());
    }
    ensure!(
        matches!(
            scheme,
            "ss" | "vless" | "trojan" | "tuic" | "hysteria2" | "anytls"
        ),
        "不支持的节点链接协议"
    );
    let (authority, options) = body.split_once('?').unwrap_or((body, ""));
    let mut q = query(options)?;
    let legacy = scheme == "ss" && !authority.contains('@');
    let legacy_ss;
    let authority = if legacy {
        legacy_ss = decode64(authority)?;
        legacy_ss.as_str()
    } else {
        authority.strip_suffix('/').unwrap_or(authority)
    };
    let (user, endpoint) = authority
        .rsplit_once('@')
        .context("节点链接缺少凭据或服务器")?;
    let normalized;
    let mut ports = None;
    let endpoint = if scheme == "hysteria2" {
        if let Some((host, range)) = endpoint
            .rsplit_once(':')
            .filter(|(_, p)| p.contains([',', '-']))
        {
            let first = first_hopping_port(range)?;
            ports = Some(range);
            normalized = format!("{host}:{first}");
            normalized.as_str()
        } else {
            endpoint
        }
    } else {
        endpoint
    };
    let (host, p) = host_and_port(endpoint, (scheme == "hysteria2").then_some(443))?;
    let mut out = json!({"type":scheme,"name":name.unwrap_or_else(||format!("{host}:{p}")),"server":host,"port":p});
    ensure!(!user.is_empty(), "节点链接缺少凭据");
    convert(scheme, user, legacy, ports, &mut q, &mut out)?;
    ensure!(q.is_empty(), "分享链接含不支持的参数，未按默认值替换");
    Ok(out)
}

fn unescape(s: &str) -> Result<String> {
    let mut iter = s.bytes();
    let mut out = Vec::with_capacity(s.len());
    while let Some(b) = iter.next() {
        if b == b'%' {
            let mut hex = || {
                iter.next()
                    .and_then(|c| (c as char).to_digit(16))
                    .context("链接含无效的百分号编码")
            };
            out.push((hex()? * 16 + hex()?) as u8);
        } else {
            out.push(b);
        }
    }
    let text = String::from_utf8(out).map_err(|_| anyhow::anyhow!("链接文本不是 UTF-8"))?;
    ensure!(!text.chars().any(char::is_control), "链接含控制字符");
    Ok(text)
}

fn decode64(s: &str) -> Result<String> {
    [
        &b64::STANDARD,
        &b64::STANDARD_NO_PAD,
        &b64::URL_SAFE,
        &b64::URL_SAFE_NO_PAD,
    ]
    .into_iter()
    .find_map(|e| e.decode(s).ok())
    .and_then(|b| String::from_utf8(b).ok())
    .context("分享链接的 Base64 载荷无效")
}

fn flag(s: &str) -> Result<bool> {
    match s.to_ascii_lowercase().as_str() {
        "0" | "false" => Ok(false),
        "1" | "true" => Ok(true),
        _ => bail!("布尔型链接参数无效"),
    }
}

fn port(s: &str) -> Result<u16> {
    ensure!(s.bytes().all(|b| b.is_ascii_digit()), "节点端口无效");
    s.parse::<u16>()
        .ok()
        .filter(|p| *p != 0)
        .context("节点端口无效")
}

fn first_hopping_port(range: &str) -> Result<u16> {
    let mut first = None;
    for segment in range.split(',') {
        let (start, end) = segment.split_once('-').unwrap_or((segment, segment));
        let start = port(start)?;
        ensure!(start <= port(end)?, "HY2 跳端口范围无效");
        first.get_or_insert(start);
    }
    first.context("HY2 缺少跳端口")
}

fn host_and_port(endpoint: &str, default: Option<u16>) -> Result<(String, u16)> {
    ensure!(
        !endpoint.contains(['@', '/', '?', '#', char::from(92), '%'])
            && !endpoint.chars().any(char::is_whitespace),
        "节点服务器地址无效"
    );
    let u = Url::parse(&format!("node://{endpoint}"))
        .map_err(|_| anyhow::anyhow!("节点服务器地址无效"))?;
    let host = match u.host().context("节点缺少服务器")? {
        Host::Ipv6(addr) => addr.to_string(),
        v => v.to_string(),
    };
    ensure!(!endpoint.ends_with(':'), "节点端口无效");
    let p = u
        .port()
        .or(default)
        .filter(|n| *n > 0)
        .context("节点缺少有效端口")?;
    Ok((host, p))
}

fn query(s: &str) -> Result<Fields> {
    let mut map = Fields::new();
    for pair in s.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').context("链接查询参数缺少值")?;
        ensure!(
            map.insert(unescape(k)?, unescape(v)?).is_none(),
            "链接含重复的查询参数"
        );
    }
    Ok(map)
}

fn move_str(q: &mut Fields, out: &mut Value, src: &str, dst: &str) {
    if let Some(s) = q.remove(src).filter(|s| !s.is_empty()) {
        out[dst] = json!(s);
    }
}

fn transport(out: &mut Value, q: &mut Fields) -> Result<()> {
    let network = q.remove("type").unwrap_or_else(|| "tcp".into());
    match network.as_str() {
        "tcp" => {}
        "ws" => {
            if let Some(path) = q.remove("path") {
                out["ws-opts"]["path"] = json!(path);
            }
            if let Some(host) = q.remove("host") {
                out["ws-opts"]["headers"]["Host"] = json!(host);
            }
        }
        "grpc" => {
            if let Some(service) = q.remove("serviceName") {
                out["grpc-opts"]["grpc-service-name"] = json!(service);
            }
            ensure!(
                q.remove("mode").is_none_or(|m| m == "gun" || m.is_empty()),
                "不支持该 gRPC 模式"
            );
        }
        _ => bail!("此节点传输方式不受支持"),
    }
    out["network"] = json!(network);
    ensure!(
        q.remove("headerType")
            .is_none_or(|s| s == "none" || s.is_empty()),
        "不支持该传输头类型"
    );
    Ok(())
}

fn tls(out: &mut Value, q: &mut Fields, sni_key: &str) -> Result<()> {
    move_str(q, out, "sni", sni_key);
    move_str(q, out, "fp", "client-fingerprint");
    if let Some(s) = q.remove("alpn").filter(|s| !s.is_empty()) {
        let parts: Vec<_> = s.split(',').map(str::trim).collect();
        ensure!(parts.iter().all(|x| !x.is_empty()), "ALPN 列表无效");
        out["alpn"] = json!(parts);
    }
    let mut insecure = None;
    for k in ["insecure", "allowInsecure", "skip-cert-verify"] {
        if let Some(s) = q.remove(k) {
            let val = flag(&s)?;
            ensure!(insecure.is_none_or(|v| v == val), "证书验证参数冲突");
            insecure = Some(val);
        }
    }
    if let Some(b) = insecure {
        out["skip-cert-verify"] = json!(b);
    }
    Ok(())
}
