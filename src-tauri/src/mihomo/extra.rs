//! Outbound types that are imported from Mihomo YAML instead of share links.
//!
//! The schema here is pinned to Mihomo v1.19.34 (`adapter/outbound`).  The
//! fields listed below are edited as parameters and every value is checked
//! before it is written to the generated config.  Any other field stays in
//! `Node::extra` verbatim; `nodes.rs` rejects dialers, interfaces and local
//! certificate files there.

use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// Kinds handled by this module.  Keep this in sync with the frontend's
/// `YamlNodeKind` and with `mihomo/nodes.rs`.
pub(crate) const KINDS: &[&str] = &["ssr", "snell", "hysteria", "ssh", "wireguard", "mieru"];

/// Common outbound keys are owned by `Node`, never by this parameter map.
#[cfg(test)]
const COMMON: &[&str] = &["name", "type", "server", "port", "udp"];
const MAX_TEXT: usize = 8192;

// SSR's adapter turns `none` into `dummy`; every other entry must be a stream
// cipher, because the SSR adapter rejects AEAD ciphers.
const SSR_CIPHERS: &[&str] = &[
    "none",
    "dummy",
    "rc4-md5",
    "aes-128-ctr",
    "aes-192-ctr",
    "aes-256-ctr",
    "aes-128-cfb",
    "aes-192-cfb",
    "aes-256-cfb",
    "chacha20",
    "chacha20-ietf",
    "xchacha20",
];
const SSR_OBFS: &[&str] = &[
    "plain",
    "http_simple",
    "http_post",
    "random_head",
    "tls1.2_ticket_auth",
    "tls1.2_ticket_fastauth",
];
const SSR_PROTOCOLS: &[&str] = &[
    "origin",
    "auth_sha1_v4",
    "auth_aes128_md5",
    "auth_aes128_sha1",
    "auth_chain_a",
    "auth_chain_b",
];
const SNELL_MODES: &[&str] = &["default", "unshaped", "unsafe-raw"];
const HYSTERIA_PROTOCOLS: &[&str] = &["udp", "wechat-video", "faketcp"];
const MIERU_LEVELS: &[&str] = &[
    "MULTIPLEXING_DEFAULT",
    "MULTIPLEXING_OFF",
    "MULTIPLEXING_LOW",
    "MULTIPLEXING_MIDDLE",
    "MULTIPLEXING_HIGH",
];
const MIERU_HANDSHAKES: &[&str] = &[
    "HANDSHAKE_DEFAULT",
    "HANDSHAKE_STANDARD",
    "HANDSHAKE_NO_WAIT",
];

#[derive(Clone, Copy)]
enum Ty {
    /// Free-form text.  May be empty; required fields are checked by `emit`.
    Text,
    /// A host name or SNI, kept shorter and without whitespace.
    Host,
    Bool,
    UInt {
        min: i64,
        max: i64,
    },
    /// Exact, case-sensitive value.
    Enum(&'static [&'static str]),
    /// Case-insensitive value, emitted in lower case (SSR names in Mihomo).
    LowerEnum(&'static [&'static str]),
    /// Hysteria bandwidth, e.g. `100 Mbps` or `100`.
    Mbps,
    /// Comma separated port/range list used by Hysteria hop ports.
    Ports,
    /// A single `begin-end` range used by Mieru.
    PortRange,
    /// JSON array of ALPN strings.
    Alpn,
    /// JSON object with only `mode` (tls/http) and `host`.
    SnellObfs,
    /// WireGuard 32-byte Base64 key (private, public or pre-shared).
    WgKey,
    WgIp4,
    WgIp6,
    /// WireGuard `reserved`: JSON array of three bytes, or Base64 of three bytes.
    Reserved,
    /// Standard Base64, used by Hysteria v1's `auth`.
    B64,
}

#[derive(Clone, Copy)]
struct Spec {
    key: &'static str,
    ty: Ty,
}

const SSR_SPEC: &[Spec] = &[
    Spec {
        key: "password",
        ty: Ty::Text,
    },
    Spec {
        key: "cipher",
        ty: Ty::LowerEnum(SSR_CIPHERS),
    },
    Spec {
        key: "obfs",
        ty: Ty::LowerEnum(SSR_OBFS),
    },
    Spec {
        key: "protocol",
        ty: Ty::LowerEnum(SSR_PROTOCOLS),
    },
    Spec {
        key: "obfs-param",
        ty: Ty::Text,
    },
    Spec {
        key: "protocol-param",
        ty: Ty::Text,
    },
];

const SNELL_SPEC: &[Spec] = &[
    Spec {
        key: "psk",
        ty: Ty::Text,
    },
    Spec {
        key: "version",
        ty: Ty::UInt { min: 1, max: 6 },
    },
    Spec {
        key: "reuse",
        ty: Ty::Bool,
    },
    Spec {
        key: "mode",
        ty: Ty::Enum(SNELL_MODES),
    },
    Spec {
        key: "obfs-opts",
        ty: Ty::SnellObfs,
    },
];

const HYSTERIA_SPEC: &[Spec] = &[
    Spec {
        key: "up",
        ty: Ty::Mbps,
    },
    Spec {
        key: "down",
        ty: Ty::Mbps,
    },
    Spec {
        key: "up-speed",
        ty: Ty::UInt {
            min: 0,
            max: 2_147_483_647,
        },
    },
    Spec {
        key: "down-speed",
        ty: Ty::UInt {
            min: 0,
            max: 2_147_483_647,
        },
    },
    Spec {
        key: "auth",
        ty: Ty::B64,
    },
    Spec {
        key: "auth-str",
        ty: Ty::Text,
    },
    Spec {
        key: "obfs",
        ty: Ty::Text,
    },
    Spec {
        key: "protocol",
        ty: Ty::Enum(HYSTERIA_PROTOCOLS),
    },
    Spec {
        key: "obfs-protocol",
        ty: Ty::Enum(HYSTERIA_PROTOCOLS),
    },
    Spec {
        key: "ports",
        ty: Ty::Ports,
    },
    Spec {
        key: "hop-interval",
        ty: Ty::UInt {
            min: 0,
            max: 2_147_483_647,
        },
    },
    Spec {
        key: "recv-window",
        ty: Ty::UInt {
            min: 0,
            max: 2_147_483_647,
        },
    },
    Spec {
        key: "recv-window-conn",
        ty: Ty::UInt {
            min: 0,
            max: 2_147_483_647,
        },
    },
    Spec {
        key: "disable-mtu-discovery",
        ty: Ty::Bool,
    },
    Spec {
        key: "fast-open",
        ty: Ty::Bool,
    },
    Spec {
        key: "sni",
        ty: Ty::Host,
    },
    Spec {
        key: "skip-cert-verify",
        ty: Ty::Bool,
    },
    Spec {
        key: "alpn",
        ty: Ty::Alpn,
    },
];

const SSH_SPEC: &[Spec] = &[
    Spec {
        key: "username",
        ty: Ty::Text,
    },
    Spec {
        key: "password",
        ty: Ty::Text,
    },
];

const WIREGUARD_SPEC: &[Spec] = &[
    Spec {
        key: "private-key",
        ty: Ty::WgKey,
    },
    Spec {
        key: "public-key",
        ty: Ty::WgKey,
    },
    Spec {
        key: "pre-shared-key",
        ty: Ty::WgKey,
    },
    Spec {
        key: "ip",
        ty: Ty::WgIp4,
    },
    Spec {
        key: "ipv6",
        ty: Ty::WgIp6,
    },
    Spec {
        key: "reserved",
        ty: Ty::Reserved,
    },
    Spec {
        key: "mtu",
        ty: Ty::UInt {
            min: 0,
            max: 65_535,
        },
    },
    Spec {
        key: "persistent-keepalive",
        ty: Ty::UInt {
            min: 0,
            max: 2_147_483_647,
        },
    },
];

const MIERU_SPEC: &[Spec] = &[
    Spec {
        key: "transport",
        ty: Ty::Enum(&["TCP", "UDP"]),
    },
    Spec {
        key: "username",
        ty: Ty::Text,
    },
    Spec {
        key: "password",
        ty: Ty::Text,
    },
    Spec {
        key: "port-range",
        ty: Ty::PortRange,
    },
    Spec {
        key: "multiplexing",
        ty: Ty::Enum(MIERU_LEVELS),
    },
    Spec {
        key: "handshake-mode",
        ty: Ty::Enum(MIERU_HANDSHAKES),
    },
];

fn spec(kind: &str) -> &'static [Spec] {
    match kind {
        "ssr" => SSR_SPEC,
        "snell" => SNELL_SPEC,
        "hysteria" => HYSTERIA_SPEC,
        "ssh" => SSH_SPEC,
        "wireguard" => WIREGUARD_SPEC,
        "mieru" => MIERU_SPEC,
        _ => &[],
    }
}

fn canonical(kind: &str) -> Result<&'static str> {
    let lower = kind.to_ascii_lowercase();
    for &known in KINDS {
        if known == lower.as_str() {
            return Ok(known);
        }
    }
    bail!("不支持的扩展节点协议")
}

/// Extract the protocol-specific fields of a Mihomo node.
///
/// `name`, `type`, `server`, `port` and `udp` belong to `Node` and are skipped.
/// Keys outside the protocol's list are left for `Node::extra`; a listed key
/// with an invalid value is still an error, because Mihomo rejects it too.
pub(crate) fn params(kind: &str, v: &Value) -> Result<BTreeMap<String, String>> {
    let kind = canonical(kind)?;
    let obj = v.as_object().context("节点必须为 JSON 对象")?;
    let fields = spec(kind);
    let mut out = BTreeMap::new();
    for field in fields {
        if let Some(value) = obj.get(field.key).filter(|value| !value.is_null()) {
            out.insert(field.key.to_string(), extract(field.ty, value, field.key)?);
        }
    }
    Ok(out)
}

/// Write validated parameters into a Mihomo outbound object.
///
/// The caller owns `name`, `type`, `server`, `port` and `udp`.  This function
/// validates required fields before touching `v`, so a failed call leaves the
/// outbound unchanged.
pub(crate) fn emit(kind: &str, p: &BTreeMap<String, String>, v: &mut Value) -> Result<()> {
    let kind = canonical(kind)?;
    ensure!(v.is_object(), "节点必须为 JSON 对象");
    let fields = spec(kind);
    for key in p.keys() {
        ensure!(
            fields.iter().any(|field| field.key == key.as_str()),
            "{kind} 节点包含不支持的字段"
        );
    }
    cross(kind, p, v)?;
    let mut writes = Vec::with_capacity(fields.len());
    let mut clears = Vec::new();
    for field in fields {
        match p.get(field.key) {
            Some(raw) => writes.push((field.key, coerce(field.ty, raw, field.key)?)),
            None => clears.push(field.key),
        }
    }
    let obj = v.as_object_mut().expect("checked object");
    for key in clears {
        obj.remove(key);
    }
    for (key, value) in writes {
        obj.insert(key.to_string(), value);
    }
    // Snell v1/v2 cannot carry UDP.  Node defaults `udp` to true when the source
    // YAML omitted it, so turn it off here instead of emitting a config that
    // Mihomo rejects at startup.
    if kind == "snell" && version(p) <= 2 {
        if obj.get("udp").and_then(Value::as_bool) == Some(true) {
            obj.insert("udp".to_string(), json!(false));
        }
    }
    Ok(())
}

fn version(p: &BTreeMap<String, String>) -> i64 {
    p.get("version")
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(1)
}

fn has(p: &BTreeMap<String, String>, key: &str) -> bool {
    p.get(key).is_some_and(|s| !s.is_empty())
}

fn need(p: &BTreeMap<String, String>, key: &str, kind: &str) -> Result<()> {
    ensure!(has(p, key), "{kind} 节点缺少 {key}");
    Ok(())
}

fn cross(kind: &str, p: &BTreeMap<String, String>, v: &Value) -> Result<()> {
    match kind {
        "ssr" => {
            for key in ["password", "cipher", "obfs", "protocol"] {
                need(p, key, kind)?;
            }
        }
        "snell" => {
            need(p, "psk", kind)?;
            let version = version(p);
            if p.get("mode").is_some_and(|mode| !mode.is_empty()) {
                ensure!(version == 6, "Snell mode 仅适用于 version 6");
            }
            if version == 6 {
                let len = p.get("psk").map(|psk| psk.as_bytes().len()).unwrap_or(0);
                ensure!(
                    (12..=255).contains(&len),
                    "Snell v6 的 psk 长度须为 12 到 255 字节"
                );
            }
        }
        "hysteria" => {
            need(p, "up", kind)?;
            need(p, "down", kind)?;
            if let (Some(a), Some(b)) = (p.get("protocol"), p.get("obfs-protocol")) {
                ensure!(a == b, "Hysteria 的 protocol 与 obfs-protocol 冲突");
            }
        }
        "ssh" => {
            need(p, "username", kind)?;
            need(p, "password", kind)?;
        }
        "wireguard" => {
            need(p, "private-key", kind)?;
            need(p, "public-key", kind)?;
            ensure!(
                has(p, "ip") || has(p, "ipv6"),
                "WireGuard 节点缺少 ip 或 ipv6"
            );
        }
        "mieru" => {
            need(p, "transport", kind)?;
            need(p, "username", kind)?;
            need(p, "password", kind)?;
            let range = has(p, "port-range");
            let port = v.get("port").and_then(Value::as_u64).unwrap_or(0);
            ensure!(
                !range || port == 0,
                "Mieru 的 port 与 port-range 不能同时设置"
            );
            ensure!(range || port != 0, "Mieru 节点缺少 port 或 port-range");
        }
        _ => unreachable!("canonical kind"),
    }
    Ok(())
}

fn extract(ty: Ty, value: &Value, key: &str) -> Result<String> {
    match ty {
        Ty::Text => {
            let s = scalar(value, key)?;
            check_text(&s, key, MAX_TEXT)?;
            Ok(s)
        }
        Ty::Host => {
            let s = scalar(value, key)?;
            check_host(&s, key)?;
            Ok(s)
        }
        Ty::Bool => bool_value(value, key),
        Ty::UInt { min, max } => uint_value(value, key, min, max),
        Ty::Enum(values) => enum_value(value, key, values, false),
        Ty::LowerEnum(values) => enum_value(value, key, values, true),
        Ty::Mbps => {
            let s = scalar(value, key)?;
            check_mbps(&s, key)?;
            Ok(s)
        }
        Ty::Ports => {
            let s = string_value(value, key)?;
            check_ports(&s, key)?;
            Ok(s)
        }
        Ty::PortRange => {
            let s = string_value(value, key)?;
            check_range(&s, key)?;
            Ok(s)
        }
        Ty::Alpn => serde_json::to_string(&alpn_values(value, key)?).context("ALPN 序列化失败"),
        Ty::SnellObfs => {
            serde_json::to_string(&obfs_values(value, key)?).context("obfs-opts 序列化失败")
        }
        Ty::WgKey => {
            let s = string_value(value, key)?;
            check_wg_key(&s, key)?;
            Ok(s)
        }
        Ty::WgIp4 => {
            let s = string_value(value, key)?;
            check_ip(&s, key, false)?;
            Ok(s)
        }
        Ty::WgIp6 => {
            let s = string_value(value, key)?;
            check_ip(&s, key, true)?;
            Ok(s)
        }
        Ty::Reserved => {
            serde_json::to_string(&reserved_values(value, key)?).context("reserved 序列化失败")
        }
        Ty::B64 => {
            let s = string_value(value, key)?;
            check_b64(&s, key)?;
            Ok(s)
        }
    }
}

fn coerce(ty: Ty, raw: &str, key: &str) -> Result<Value> {
    match ty {
        Ty::Text => {
            check_text(raw, key, MAX_TEXT)?;
            Ok(json!(raw))
        }
        Ty::Host => {
            check_host(raw, key)?;
            Ok(json!(raw))
        }
        Ty::Bool => match raw {
            "true" => Ok(json!(true)),
            "false" => Ok(json!(false)),
            _ => bail!("{key} 必须为布尔值"),
        },
        Ty::UInt { min, max } => {
            let n = raw
                .parse::<i64>()
                .map_err(|_| anyhow::anyhow!("{key} 必须为整数"))?;
            ensure!((min..=max).contains(&n), "{key} 必须在 {min} 到 {max} 之间");
            Ok(json!(n))
        }
        Ty::Enum(values) => {
            ensure!(values.contains(&raw), "{key} 的取值不受支持");
            Ok(json!(raw))
        }
        Ty::LowerEnum(values) => {
            let norm = raw.to_ascii_lowercase();
            ensure!(values.contains(&norm.as_str()), "{key} 的取值不受支持");
            Ok(json!(norm))
        }
        Ty::Mbps => {
            check_mbps(raw, key)?;
            Ok(json!(raw))
        }
        Ty::Ports => {
            check_ports(raw, key)?;
            Ok(json!(raw))
        }
        Ty::PortRange => {
            check_range(raw, key)?;
            Ok(json!(raw))
        }
        Ty::Alpn => {
            let value: Value = serde_json::from_str(raw)
                .map_err(|_| anyhow::anyhow!("{key} 必须为 JSON 字符串数组"))?;
            alpn_values(&value, key)
        }
        Ty::SnellObfs => {
            let value: Value =
                serde_json::from_str(raw).map_err(|_| anyhow::anyhow!("{key} 必须为 JSON 对象"))?;
            obfs_values(&value, key)
        }
        Ty::WgKey => {
            check_wg_key(raw, key)?;
            Ok(json!(raw))
        }
        Ty::WgIp4 => {
            check_ip(raw, key, false)?;
            Ok(json!(raw))
        }
        Ty::WgIp6 => {
            check_ip(raw, key, true)?;
            Ok(json!(raw))
        }
        Ty::Reserved => {
            let value: Value = serde_json::from_str(raw)
                .map_err(|_| anyhow::anyhow!("{key} 必须为三个字节的 JSON 数组"))?;
            reserved_values(&value, key)
        }
        Ty::B64 => {
            check_b64(raw, key)?;
            Ok(json!(raw))
        }
    }
}

fn scalar(value: &Value, key: &str) -> Result<String> {
    match value {
        Value::String(s) => Ok(s.clone()),
        Value::Number(n) => Ok(n.to_string()),
        Value::Bool(b) => Ok(b.to_string()),
        _ => bail!("{key} 必须为标量"),
    }
}

fn string_value(value: &Value, key: &str) -> Result<String> {
    value
        .as_str()
        .map(str::to_owned)
        .with_context(|| format!("{key} 必须为字符串"))
}

fn bool_value(value: &Value, key: &str) -> Result<String> {
    match value {
        Value::Bool(b) => Ok(b.to_string()),
        Value::String(s) if s == "true" || s == "false" => Ok(s.clone()),
        _ => bail!("{key} 必须为布尔值"),
    }
}

fn uint_value(value: &Value, key: &str, min: i64, max: i64) -> Result<String> {
    let n = match value {
        Value::Number(n) => n.as_i64().with_context(|| format!("{key} 必须为整数"))?,
        Value::String(s) => s
            .parse::<i64>()
            .map_err(|_| anyhow::anyhow!("{key} 必须为整数"))?,
        _ => bail!("{key} 必须为整数"),
    };
    ensure!((min..=max).contains(&n), "{key} 必须在 {min} 到 {max} 之间");
    Ok(n.to_string())
}

fn enum_value(value: &Value, key: &str, values: &[&str], lower: bool) -> Result<String> {
    let s = value
        .as_str()
        .with_context(|| format!("{key} 必须为字符串"))?;
    if lower {
        let norm = s.to_ascii_lowercase();
        ensure!(values.contains(&norm.as_str()), "{key} 的取值不受支持");
        Ok(norm)
    } else {
        ensure!(values.contains(&s), "{key} 的取值不受支持");
        Ok(s.to_string())
    }
}

fn check_text(s: &str, key: &str, max: usize) -> Result<()> {
    ensure!(s.len() <= max, "{key} 过长");
    ensure!(!s.chars().any(char::is_control), "{key} 含控制字符");
    Ok(())
}

fn check_host(s: &str, key: &str) -> Result<()> {
    ensure!(s.len() <= 253, "{key} 过长");
    ensure!(
        !s.chars().any(|c| c.is_control() || c.is_whitespace()),
        "{key} 含空白或控制字符"
    );
    Ok(())
}

/// Mirrors Mihomo's `utils.StringToBps` accepted forms and rejects zero, which
/// `HysteriaOption.Speed` treats as an error.
fn check_mbps(s: &str, key: &str) -> Result<()> {
    if let Ok(n) = s.parse::<u64>() {
        ensure!(n > 0, "{key} 必须大于 0");
        return Ok(());
    }
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    ensure!(i > 0, "{key} 必须为速率，例如 100 Mbps");
    ensure!(
        s[..i].parse::<u64>().map(|n| n > 0).unwrap_or(false),
        "{key} 必须大于 0"
    );
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i < bytes.len() && matches!(bytes[i], b'K' | b'M' | b'G' | b'T') {
        i += 1;
    }
    ensure!(
        i < bytes.len() && matches!(bytes[i], b'B' | b'b'),
        "{key} 必须为速率，例如 100 Mbps"
    );
    i += 1;
    ensure!(
        bytes
            .get(i..i + 2)
            .is_some_and(|suffix| suffix == &b"ps"[..])
            && i + 2 == bytes.len(),
        "{key} 必须为速率，例如 100 Mbps"
    );
    Ok(())
}

fn check_ports(s: &str, key: &str) -> Result<()> {
    ensure!(!s.is_empty(), "{key} 不能为空");
    for part in s.split(',') {
        ensure!(!part.is_empty(), "{key} 端口范围无效");
        let mut pieces = part.split('-');
        let begin = pieces.next().unwrap_or_default();
        let end = pieces.next().unwrap_or(begin);
        ensure!(pieces.next().is_none(), "{key} 端口范围无效");
        let begin = begin
            .parse::<u16>()
            .map_err(|_| anyhow::anyhow!("{key} 端口范围无效"))?;
        let end = end
            .parse::<u16>()
            .map_err(|_| anyhow::anyhow!("{key} 端口范围无效"))?;
        ensure!(begin > 0 && begin <= end, "{key} 端口范围无效");
    }
    Ok(())
}

fn check_range(s: &str, key: &str) -> Result<()> {
    let (begin, end) = s
        .split_once('-')
        .with_context(|| format!("{key} 须为 起-止 端口范围"))?;
    ensure!(!end.contains('-'), "{key} 端口范围无效");
    let begin = begin
        .parse::<u16>()
        .map_err(|_| anyhow::anyhow!("{key} 端口范围无效"))?;
    let end = end
        .parse::<u16>()
        .map_err(|_| anyhow::anyhow!("{key} 端口范围无效"))?;
    ensure!(begin > 0 && begin <= end, "{key} 端口范围无效");
    Ok(())
}

fn alpn_values(value: &Value, key: &str) -> Result<Value> {
    let items = value
        .as_array()
        .with_context(|| format!("{key} 必须为字符串数组"))?;
    ensure!(!items.is_empty() && items.len() <= 32, "{key} 数量无效");
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let s = item
            .as_str()
            .with_context(|| format!("{key} 必须为字符串数组"))?;
        ensure!(
            !s.is_empty()
                && s.len() <= 64
                && !s.chars().any(|c| c.is_control() || c.is_whitespace()),
            "{key} 的 ALPN 项无效"
        );
        out.push(json!(s));
    }
    Ok(Value::Array(out))
}

fn obfs_values(value: &Value, key: &str) -> Result<Value> {
    let fields = value
        .as_object()
        .with_context(|| format!("{key} 必须为对象"))?;
    let mut out = Map::new();
    for (name, value) in fields {
        match name.as_str() {
            "mode" => {
                let mode = value
                    .as_str()
                    .with_context(|| format!("{key}.mode 必须为字符串"))?;
                ensure!(
                    mode.is_empty() || matches!(mode, "tls" | "http"),
                    "{key}.mode 仅支持 tls 或 http"
                );
                out.insert(name.clone(), json!(mode));
            }
            "host" => {
                let host = scalar(value, "obfs-opts.host")?;
                check_host(&host, "obfs-opts.host")?;
                out.insert(name.clone(), json!(host));
            }
            _ => bail!("{key} 包含不支持的子字段"),
        }
    }
    ensure!(!out.is_empty(), "{key} 不能为空");
    Ok(Value::Object(out))
}

fn reserved_values(value: &Value, key: &str) -> Result<Value> {
    let bytes: Vec<u8> = match value {
        Value::Array(items) => {
            ensure!(items.len() == 3, "{key} 必须为三个字节");
            items
                .iter()
                .map(|item| {
                    let n = item
                        .as_u64()
                        .with_context(|| format!("{key} 必须为三个字节"))?;
                    ensure!(n <= 255, "{key} 的每个字节须在 0 到 255 之间");
                    Ok(n as u8)
                })
                .collect::<Result<_>>()?
        }
        Value::String(s) => {
            let raw = STANDARD
                .decode(s)
                .map_err(|_| anyhow::anyhow!("{key} 不是有效的 Base64"))?;
            ensure!(raw.len() == 3, "{key} 必须为三个字节");
            raw
        }
        _ => bail!("{key} 必须为三个字节的数组或 Base64"),
    };
    Ok(json!(bytes))
}

fn check_wg_key(s: &str, key: &str) -> Result<()> {
    check_text(s, key, 128)?;
    if s.is_empty() {
        return Ok(());
    }
    let raw = STANDARD
        .decode(s)
        .map_err(|_| anyhow::anyhow!("{key} 不是有效的 Base64"))?;
    ensure!(raw.len() == 32, "{key} 必须为 32 字节的 WireGuard 密钥");
    Ok(())
}

fn check_b64(s: &str, key: &str) -> Result<()> {
    check_text(s, key, MAX_TEXT)?;
    if s.is_empty() {
        return Ok(());
    }
    STANDARD
        .decode(s)
        .map_err(|_| anyhow::anyhow!("{key} 不是有效的 Base64"))?;
    Ok(())
}

fn check_ip(s: &str, key: &str, v6: bool) -> Result<()> {
    check_text(s, key, 128)?;
    if s.is_empty() {
        return Ok(());
    }
    let (address, prefix) = match s.split_once('/') {
        Some((address, prefix)) => (address, Some(prefix)),
        None => (s, None),
    };
    if v6 {
        address
            .parse::<std::net::Ipv6Addr>()
            .with_context(|| format!("{key} 必须为 IPv6 地址"))?;
        if let Some(prefix) = prefix {
            ensure!(!prefix.is_empty(), "{key} 的 IPv6 前缀无效");
            let prefix = prefix
                .parse::<u8>()
                .map_err(|_| anyhow::anyhow!("{key} 的 IPv6 前缀无效"))?;
            ensure!(prefix <= 128, "{key} 的 IPv6 前缀无效");
        }
    } else {
        address
            .parse::<std::net::Ipv4Addr>()
            .with_context(|| format!("{key} 必须为 IPv4 地址"))?;
        if let Some(prefix) = prefix {
            ensure!(!prefix.is_empty(), "{key} 的 IPv4 前缀无效");
            let prefix = prefix
                .parse::<u8>()
                .map_err(|_| anyhow::anyhow!("{key} 的 IPv4 前缀无效"))?;
            ensure!(prefix <= 32, "{key} 的 IPv4 前缀无效");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wg_key() -> String {
        STANDARD.encode([7u8; 32])
    }

    /// 整个节点的导入结果：未列出的字段留在 `Node::extra`，由 nodes.rs 统一拦截。
    fn node(v: Value) -> Result<super::super::nodes::Node> {
        super::super::nodes::Node::from_value(&v)
    }

    fn base(kind: &str) -> Value {
        json!({
            "name": "fixture",
            "type": kind,
            "server": "example.invalid",
            "port": 443,
            "udp": true
        })
    }

    #[test]
    fn kinds_are_the_frontend_yaml_kinds() {
        assert_eq!(
            KINDS,
            &["ssr", "snell", "hysteria", "ssh", "wireguard", "mieru"][..]
        );
        for kind in KINDS {
            assert!(super::spec(kind)
                .iter()
                .all(|field| !COMMON.contains(&field.key)));
        }
    }

    #[test]
    fn ssr_round_trip_and_rejections() {
        let raw = json!({
            "name": "ssr", "type": "ssr", "server": "example.invalid", "port": 443,
            "password": "pw", "cipher": "AES-256-CFB", "obfs": "HTTP_SIMPLE",
            "obfs-param": "cdn.example", "protocol": "auth_aes128_md5",
            "protocol-param": "user:pass", "udp": true
        });
        let p = params("ssr", &raw).unwrap();
        assert_eq!(p["cipher"], "aes-256-cfb");
        assert_eq!(p["obfs"], "http_simple");
        let mut out = base("ssr");
        emit("ssr", &p, &mut out).unwrap();
        assert_eq!(out["password"], "pw");
        assert_eq!(out["cipher"], "aes-256-cfb");
        assert_eq!(out["obfs-param"], "cdn.example");
        assert_eq!(out["protocol"], "auth_aes128_md5");

        assert!(params("ssr", &json!({"type":"ssr","cipher":"aes-128-gcm","obfs":"plain","protocol":"origin","password":"x"})).is_err());
        // Keys outside the list are left to `Node::extra`, not parameters.
        let p = params("ssr", &json!({"type":"ssr","cipher":"aes-256-cfb","obfs":"plain","protocol":"origin","password":"x","group":"g"})).unwrap();
        assert!(!p.contains_key("group"));
        let mut missing = base("ssr");
        assert!(emit("ssr", &BTreeMap::new(), &mut missing).is_err());
    }

    #[test]
    fn snell_obfs_and_version_checks() {
        let raw = json!({
            "type": "snell", "server": "example.invalid", "port": 443,
            "psk": "0123456789ab", "version": 4, "reuse": true,
            "obfs-opts": {"mode": "tls", "host": "bing.com"}, "udp": true
        });
        let p = params("snell", &raw).unwrap();
        assert!(p["obfs-opts"].contains("\"mode\":\"tls\""));
        let mut out = base("snell");
        emit("snell", &p, &mut out).unwrap();
        assert_eq!(out["version"], 4);
        assert_eq!(out["reuse"], true);
        assert_eq!(out["obfs-opts"]["host"], "bing.com");

        // Snell v6 needs a 12-byte PSK and is the only version with `mode`.
        let v6 = json!({
            "type": "snell", "server": "example.invalid", "port": 443,
            "psk": "123456789012", "version": 6, "mode": "unshaped", "udp": true
        });
        let p6 = params("snell", &v6).unwrap();
        let mut out6 = base("snell");
        emit("snell", &p6, &mut out6).unwrap();
        assert_eq!(out6["mode"], "unshaped");
        let mut short = base("snell");
        let short_p = params(
            "snell",
            &json!({
                "type":"snell","server":"example.invalid","port":443,"psk":"short","version":6
            }),
        )
        .unwrap();
        assert!(emit("snell", &short_p, &mut short).is_err());

        // Modes belong to v6 only; plugin-style obfs modes are out of scope.
        let bad_mode = params(
            "snell",
            &json!({
                "type":"snell","server":"example.invalid","port":443,"psk":"0123456789ab",
                "version":4,"mode":"unshaped"
            }),
        )
        .unwrap();
        let mut bad_mode_out = base("snell");
        assert!(emit("snell", &bad_mode, &mut bad_mode_out).is_err());
        assert!(params(
            "snell",
            &json!({
                "type":"snell","server":"example.invalid","port":443,"psk":"0123456789ab",
                "version":4,"obfs-opts":{"mode":"restls","host":"x"}
            })
        )
        .is_err());
        assert!(node(json!({
            "type":"snell","server":"example.invalid","port":443,"psk":"0123456789ab",
            "private-key":"x"
        }))
        .is_err());

        // v1/v2 cannot UDP; the generic Node default of true is corrected.
        let p1 = params(
            "snell",
            &json!({
                "type":"snell","server":"example.invalid","port":443,"psk":"0123456789ab",
                "version":1,"udp":true
            }),
        )
        .unwrap();
        let mut out1 = base("snell");
        out1["udp"] = json!(true);
        emit("snell", &p1, &mut out1).unwrap();
        assert_eq!(out1["udp"], false);
    }

    #[test]
    fn hysteria_round_trip_and_rejections() {
        let auth = STANDARD.encode(b"token");
        let raw = json!({
            "type": "hysteria", "server": "example.invalid", "port": 443,
            "up": "100 Mbps", "down": "50 Mbps", "protocol": "wechat-video",
            "obfs": "secret", "sni": "example.invalid", "skip-cert-verify": true,
            "alpn": ["hysteria"], "ports": "20000-30000,30001",
            "hop-interval": 15, "fast-open": true, "auth": auth, "udp": true
        });
        let p = params("hysteria", &raw).unwrap();
        assert_eq!(p["up"], "100 Mbps");
        assert_eq!(p["alpn"], "[\"hysteria\"]");
        let mut out = base("hysteria");
        emit("hysteria", &p, &mut out).unwrap();
        assert_eq!(out["up"], "100 Mbps");
        assert_eq!(out["ports"], "20000-30000,30001");
        assert_eq!(out["skip-cert-verify"], true);
        assert_eq!(out["alpn"][0], "hysteria");
        assert_eq!(out["hop-interval"], 15);

        assert!(params(
            "hysteria",
            &json!({"type":"hysteria","up":"fast","down":"50 Mbps"})
        )
        .is_err());
        assert!(params(
            "hysteria",
            &json!({"type":"hysteria","up":"0 Mbps","down":"50 Mbps"})
        )
        .is_err());
        assert!(params(
            "hysteria",
            &json!({"type":"hysteria","up":"10 Mbps","down":"10 Mbps","ports":"0-10"})
        )
        .is_err());
        assert!(params(
            "hysteria",
            &json!({"type":"hysteria","up":"10 Mbps","down":"10 Mbps","auth":"not base64"})
        )
        .is_err());
        let pinned = |fp: &str| node(json!({"type":"hysteria","server":"example.invalid","port":443,"up":"10 Mbps","down":"10 Mbps","fingerprint":fp}));
        assert!(pinned("x").is_err());
        assert!(pinned(&STANDARD.encode([1u8; 32])).is_err());
        assert_eq!(pinned(&"AB:".repeat(32)[..95]).unwrap().extra["fingerprint"], "AB:".repeat(32)[..95]);
        assert!(params("hysteria", &json!({"type":"hysteria","up":"10 Mbps","down":"10 Mbps","protocol":"udp","obfs-protocol":"faketcp"})).is_ok());
        let conflict = params("hysteria", &json!({"type":"hysteria","up":"10 Mbps","down":"10 Mbps","protocol":"udp","obfs-protocol":"faketcp"})).unwrap();
        let mut out2 = base("hysteria");
        assert!(emit("hysteria", &conflict, &mut out2).is_err());
    }

    #[test]
    fn ssh_needs_a_password_and_no_key_file() {
        let raw = json!({
            "type": "ssh", "server": "example.invalid", "port": 22,
            "username": "user", "password": "secret", "udp": false
        });
        let p = params("ssh", &raw).unwrap();
        let mut out = base("ssh");
        emit("ssh", &p, &mut out).unwrap();
        assert_eq!(out["username"], "user");
        assert_eq!(out["password"], "secret");

        let keyed = |key: &str| node(json!({
            "type":"ssh","server":"example.invalid","port":22,
            "username":"user","password":"secret","private-key":key
        }));
        assert!(keyed("marker").is_err());
        assert!(keyed("-----BEGIN OPENSSH PRIVATE KEY-----\nAAAA\n-----END OPENSSH PRIVATE KEY-----\n").is_ok());
        let mut missing = base("ssh");
        let no_password = params(
            "ssh",
            &json!({
                "type":"ssh","server":"example.invalid","port":22,"username":"user"
            }),
        )
        .unwrap();
        assert!(emit("ssh", &no_password, &mut missing).is_err());
    }

    #[test]
    fn wireguard_round_trip_and_rejections() {
        let key = wg_key();
        let raw = json!({
            "type": "wireguard", "server": "example.invalid", "port": 51820,
            "private-key": key, "public-key": key, "pre-shared-key": key,
            "ip": "10.0.0.2", "ipv6": "fd00::2/128", "reserved": [1, 2, 3],
            "mtu": 1408, "persistent-keepalive": 25, "udp": true
        });
        let p = params("wireguard", &raw).unwrap();
        assert_eq!(p["reserved"], "[1,2,3]");
        let mut out = base("wireguard");
        emit("wireguard", &p, &mut out).unwrap();
        assert_eq!(out["ip"], "10.0.0.2");
        assert_eq!(out["reserved"], json!([1, 2, 3]));
        assert_eq!(out["mtu"], 1408);

        // Base64 reserved input is canonicalised to the array Mihomo expects.
        let encoded = STANDARD.encode([9u8, 8, 7]);
        let p2 = params(
            "wireguard",
            &json!({
                "type":"wireguard","server":"example.invalid","port":51820,
                "private-key":key,"public-key":key,"ip":"10.0.0.2","reserved":encoded
            }),
        )
        .unwrap();
        assert_eq!(p2["reserved"], "[9,8,7]");

        let bad_key = STANDARD.encode([7u8; 31]);
        assert!(params(
            "wireguard",
            &json!({
                "type":"wireguard","server":"example.invalid","port":51820,
                "private-key":bad_key,"public-key":key,"ip":"10.0.0.2"
            })
        )
        .is_err());
        assert!(params(
            "wireguard",
            &json!({
                "type":"wireguard","server":"example.invalid","port":51820,
                "private-key":key,"public-key":key,"ip":"10.0.0.2","reserved":[1,2]
            })
        )
        .is_err());
        let no_ip = params(
            "wireguard",
            &json!({
                "type":"wireguard","server":"example.invalid","port":51820,
                "private-key":key,"public-key":key
            }),
        )
        .unwrap();
        let mut missing = base("wireguard");
        assert!(emit("wireguard", &no_ip, &mut missing).is_err());
        // 顶层 private-key 是 WireGuard 密钥，不按证书文件拦截；peers 原样保留。
        let n = node(json!({
            "type":"wireguard","server":"example.invalid","port":51820,
            "private-key":key,"public-key":key,"ip":"10.0.0.2","peers":[]
        }))
        .unwrap();
        assert_eq!(n.extra["peers"], json!([]));
        assert_eq!(n.outbound().unwrap()["private-key"], key);
    }

    #[test]
    fn mieru_round_trip_and_rejections() {
        let raw = json!({
            "type": "mieru", "server": "example.invalid", "port": 443,
            "transport": "TCP", "username": "user", "password": "secret",
            "multiplexing": "MULTIPLEXING_LOW",
            "handshake-mode": "HANDSHAKE_NO_WAIT", "udp": true
        });
        let p = params("mieru", &raw).unwrap();
        let mut out = base("mieru");
        emit("mieru", &p, &mut out).unwrap();
        assert_eq!(out["transport"], "TCP");
        assert_eq!(out["username"], "user");
        assert_eq!(out["multiplexing"], "MULTIPLEXING_LOW");

        assert!(params(
            "mieru",
            &json!({
                "type":"mieru","server":"example.invalid","port":443,
                "transport":"udp","username":"u","password":"p"
            })
        )
        .is_err());
        let n = node(json!({
            "type":"mieru","server":"example.invalid","port":443,
            "transport":"TCP","username":"u","password":"p",
            "traffic-pattern":"opaque"
        }))
        .unwrap();
        assert_eq!(n.extra["traffic-pattern"], "opaque");
        assert!(params(
            "mieru",
            &json!({
                "type":"mieru","server":"example.invalid","port":443,
                "transport":"TCP","username":"u","password":"p",
                "port-range":"1000-2000"
            })
        )
        .is_ok());
        let ranged = params(
            "mieru",
            &json!({
                "type":"mieru","server":"example.invalid","port":443,
                "transport":"TCP","username":"u","password":"p",
                "port-range":"1000-2000"
            }),
        )
        .unwrap();
        let mut conflict = base("mieru");
        assert!(emit("mieru", &ranged, &mut conflict).is_err());
    }

    #[test]
    fn errors_do_not_echo_secret_values() {
        let error = params(
            "ssh",
            &json!({
                "type":"ssh","server":"example.invalid","port":22,
                "username":"user","password":["marker-secret"],"private-key":"marker-key"
            }),
        )
        .unwrap_err()
        .to_string();
        assert!(!error.contains("marker-secret"));
        assert!(!error.contains("marker-key"));
        assert!(!error.contains("private-key"));
    }

    #[test]
    fn errors_do_not_echo_unknown_names() {
        let unknown = "credential-like-name";
        let mut top = json!({
            "type":"ssh","server":"example.invalid","port":22,
            "username":"user","password":"secret"
        });
        top.as_object_mut()
            .unwrap()
            .insert(unknown.to_string(), json!("x"));
        assert!(!params("ssh", &top).unwrap().contains_key(unknown));
        let mut opts = Map::new();
        opts.insert(unknown.to_string(), json!("x"));
        let mut nested = json!({
            "type":"snell","server":"example.invalid","port":443,
            "psk":"0123456789ab"
        });
        nested["obfs-opts"] = Value::Object(opts);
        for (kind, value) in [
            (
                unknown,
                json!({"type":"ssh","server":"example.invalid","port":22}),
            ),
            ("snell", nested),
        ] {
            let error = params(kind, &value).unwrap_err().to_string();
            assert!(!error.contains(unknown), "{error}");
        }
        let mut p = BTreeMap::new();
        p.insert(unknown.to_string(), "x".to_string());
        let error = emit("ssh", &p, &mut base("ssh")).unwrap_err().to_string();
        assert!(!error.contains(unknown), "{error}");
    }
}
