use super::*;

const UUID: &str = "2f6247e7-8149-47d9-b7e5-73cf37b74657";

fn one(link: &str) -> Value {
    let mut v = parse(link).unwrap_or_else(|e| panic!("{link}: {e}"));
    assert_eq!(v.len(), 1);
    v.remove(0)
}

fn check(link: &str, kind: &str, fields: &[(&str, Value)]) {
    let v = one(link);
    assert_eq!(v["type"], kind, "{link}");
    for (path, want) in fields {
        assert_eq!(v.pointer(path), Some(want), "{kind}: {path}");
    }
}

#[test]
fn supported_families_and_decoded_fields() {
    let vm = b64::STANDARD.encode(json!({"v":"2","ps":"VM","add":"localhost","port":443,"id":UUID,"aid":0,"net":"ws","path":"/a","host":"test.invalid","tls":"tls","sni":"test.invalid"}).to_string());
    let ss = b64::URL_SAFE_NO_PAD.encode("aes-128-gcm:fixture%40+@");
    let ss_old = b64::STANDARD.encode("aes-128-gcm:fixture%40+@@localhost:8388");
    check("anytls://demo%2B%40@[::1]:443/?insecure=1&sni=test.invalid&min-idle-session=2#%E6%B5%8B%E8%AF%95", "anytls", &[("/name", json!("测试")), ("/password", json!("demo+@")), ("/server", json!("::1")), ("/min-idle-session", json!(2)), ("/skip-cert-verify", json!(true))]);
    check("hy2://fixture@localhost:23001-24000?sni=test.invalid&up=1000&down=1000&insecure=true", "hysteria2", &[("/ports", json!("23001-24000")), ("/port", json!(23001)), ("/up", json!("1000")), ("/down", json!("1000"))]);
    check("hysteria2://raw+plus@localhost", "hysteria2", &[("/password", json!("raw+plus")), ("/port", json!(443))]);
    check(&format!("vless://{UUID}@localhost:443?type=grpc&serviceName=testing&security=tls"), "vless", &[("/uuid", json!(UUID)), ("/grpc-opts/grpc-service-name", json!("testing")), ("/tls", json!(true)), ("/client-fingerprint", json!("chrome"))]);
    check(&format!("vmess://{vm}"), "vmess", &[("/uuid", json!(UUID)), ("/ws-opts/headers/Host", json!("test.invalid")), ("/ws-opts/path", json!("/a")), ("/servername", json!("test.invalid")), ("/tls", json!(true))]);
    check("trojan://fixture%23%3A@localhost:8443?type=ws&path=%2Fa&security=tls", "trojan", &[("/password", json!("fixture#:")), ("/ws-opts/path", json!("/a")), ("/network", json!("ws"))]);
    check(&format!("ss://{ss}@localhost:8388#ss"), "ss", &[("/cipher", json!("aes-128-gcm")), ("/password", json!("fixture%40+@"))]);
    check(&format!("ss://{ss_old}"), "ss", &[("/password", json!("fixture%40+@")), ("/server", json!("localhost"))]);
    check(&format!("tuic://{UUID}:%2B%3A@localhost:443?congestion_control=bbr&alpn=h3,h2"), "tuic", &[("/password", json!("+:")), ("/congestion-controller", json!("bbr")), ("/alpn", json!(["h3", "h2"]))]);
}

#[test]
fn anytls_preserves_session_options_and_decodes_password_once() {
    let out = one("anytls://fixture+%25%2540%40@[::1]:443/?sni=edge.invalid&alpn=h2,http%2F1.1&idle-session-check-interval=15&idle-session-timeout=45&min-idle-session=3");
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
        let out = one(&format!("hy2://fixture@[::1]:443?{key}=4000-4100%2C8443"));
        assert_eq!(out["server"], "::1");
        assert_eq!(out["port"], 443);
        assert_eq!(out["ports"], "4000-4100,8443");
    }
}

/// v2rayN、3x-ui 导出的常见写法：未知参数忽略，别名参数生效。
#[test]
fn client_specific_parameters() {
    let pin = [0xabu8; 32];
    let v = one(&format!("hy2://fixture@localhost:443?security=tls&sni=a.invalid&insecure=1&mport=20000-30000&pinnedPeerCertSha256={}&obfs=none#x", b64::STANDARD.encode(pin).replace('+', "%2B").replace('/', "%2F").replace('=', "%3D")));
    assert_eq!(v["fingerprint"], "ab".repeat(32));
    assert_eq!(v["ports"], "20000-30000");
    assert_eq!(v["skip-cert-verify"], true);
    assert!(v.get("obfs").is_none());
    let colon = std::iter::repeat_n("AB", 32).collect::<Vec<_>>().join(":");
    assert_eq!(one(&format!("hy2://f@localhost?pinSHA256={colon}"))["fingerprint"], "ab".repeat(32));
    assert!(one("hy2://f@localhost?pinSHA256=short").get("fingerprint").is_none());

    let r = one(&format!("vless://{UUID}@localhost:443?encryption=none&flow=xtls-rprx-vision&security=reality&sni=a.invalid&fp=firefox&pbk=PUBLIC&sid=ab&spx=%2F&type=tcp&headerType=none&mode=multi#r"));
    assert_eq!(r["flow"], "xtls-rprx-vision");
    assert_eq!(r["client-fingerprint"], "firefox");
    assert_eq!(r["reality-opts"], json!({"public-key":"PUBLIC","short-id":"ab"}));
    assert_eq!(r["servername"], "a.invalid");
    assert_eq!(r["network"], "tcp");
    assert_eq!(r["xudp"], true);
    assert!(r.get("encryption").is_none() && r.get("spx").is_none());

    let t = one("trojan://pw@localhost:443?peer=p.invalid&type=ws&host=h.invalid&path=%2Fws%3Fed%3D2048&allowInsecure=1");
    assert_eq!(t["sni"], "p.invalid");
    assert_eq!(t["ws-opts"], json!({"path":"/ws","headers":{"Host":"h.invalid"},"max-early-data":2048,"early-data-header-name":"Sec-WebSocket-Protocol"}));
    assert_eq!(t["skip-cert-verify"], true);

    let a = one("anytls://pw@localhost:443?security=tls&type=tcp&fp=chrome&alpn=h2%2Chttp%2F1.1&insecure=0");
    assert_eq!(a["client-fingerprint"], "chrome");
    assert_eq!(a["skip-cert-verify"], false);
    assert!(a.get("type").is_some_and(|t| t == "anytls") && a.get("network").is_none());

    // 只写 servername 的导出方式。
    assert_eq!(one(&format!("vless://{UUID}@localhost:443?security=tls&servername=s.invalid"))["servername"], "s.invalid");
    assert_eq!(one("trojan://pw@localhost:443?servername=s.invalid")["sni"], "s.invalid");

    // 同名参数取第一个，与 Mihomo 相同。
    assert_eq!(one("anytls://pw@localhost:443?insecure=1&insecure=0")["skip-cert-verify"], true);
}

#[test]
fn transports() {
    let x = one(&format!("vless://{UUID}@localhost:443?type=xhttp&path=%2Fx&host=h.invalid&mode=auto&security=tls&extra=%7B%22xPaddingBytes%22%3A%22100-1000%22%2C%22noGRPCHeader%22%3Atrue%2C%22xmux%22%3A%7B%22maxConcurrency%22%3A%2216-32%22%7D%7D"));
    assert_eq!(x["network"], "xhttp");
    assert_eq!(x["xhttp-opts"], json!({"path":"/x","host":"h.invalid","mode":"auto","x-padding-bytes":"100-1000","no-grpc-header":true,"reuse-settings":{"max-concurrency":"16-32"}}));
    let u = one(&format!("vless://{UUID}@localhost:80?type=httpupgrade&path=%2Fu&host=h.invalid&ed=2048"));
    assert_eq!(u["network"], "ws");
    assert_eq!(u["ws-opts"]["v2ray-http-upgrade"], true);
    assert_eq!(u["ws-opts"]["v2ray-http-upgrade-fast-open"], true);
    let h = one(&format!("vless://{UUID}@localhost:80?type=tcp&headerType=http&host=h.invalid&path=%2Fp"));
    assert_eq!(h["network"], "http");
    assert_eq!(h["http-opts"], json!({"path":["/p"],"headers":{"Host":["h.invalid"]}}));
    let h2 = one(&format!("vless://{UUID}@localhost:443?type=http&host=h.invalid&security=tls"));
    assert_eq!(h2["network"], "h2");
    assert_eq!(h2["h2-opts"], json!({"path":"/","host":["h.invalid"]}));
    let aead = one(&format!("vmess://{UUID}@localhost:443?type=grpc&serviceName=g&security=tls&encryption=aes-128-gcm"));
    assert_eq!((aead["cipher"].as_str(), aead["alterId"].as_u64()), (Some("aes-128-gcm"), Some(0)));
    assert_eq!(aead["grpc-opts"]["grpc-service-name"], "g");
    let vm = b64::STANDARD.encode(json!({"ps":"P","add":"::1","port":"8080","id":UUID,"aid":"2","net":"ws","path":"/w?ed=2048","host":"h.invalid","tls":""}).to_string());
    let v = one(&format!("vmess://{vm}"));
    assert_eq!((v["server"].as_str(), v["port"].as_u64(), v["alterId"].as_u64()), (Some("::1"), Some(8080), Some(2)));
    assert_eq!(v["ws-opts"]["path"], "/w");
    assert_eq!(v["ws-opts"]["max-early-data"], 2048);
    assert!(v.get("tls").is_none());
}

#[test]
fn shadowsocks_variants() {
    let plain = one("ss://2022-blake3-aes-128-gcm:YWJj%2BZGVm%3D%3D@localhost:8388#p");
    assert_eq!((plain["cipher"].as_str(), plain["password"].as_str()), (Some("2022-blake3-aes-128-gcm"), Some("YWJj+ZGVm==")));
    let enc = b64::STANDARD.encode("chacha20-ietf-poly1305:pw");
    let obfs = one(&format!("ss://{}@localhost:8388/?plugin=obfs-local%3Bobfs%3Dtls%3Bobfs-host%3Dh.invalid#o", enc.replace('=', "%3D")));
    assert_eq!(obfs["plugin"], "obfs");
    assert_eq!(obfs["plugin-opts"], json!({"mode":"tls","host":"h.invalid"}));
    let v2 = one(&format!("ss://{enc}@localhost:443?plugin=v2ray-plugin%3Bmode%3Dwebsocket%3Bhost%3Dh.invalid%3Bpath%3D%2Fp%3Btls&uot=1"));
    assert_eq!(v2["plugin-opts"], json!({"mode":"websocket","tls":true,"host":"h.invalid","path":"/p"}));
    assert_eq!(v2["udp-over-tcp"], true);
    assert!(parse(&format!("ss://{enc}@localhost:443?plugin=kcptun%3Bkey%3Dx")).is_err());
}

#[test]
fn ssr_hysteria_tuic_v4_and_mieru() {
    let pw = b64::URL_SAFE_NO_PAD.encode("pw");
    let remarks = b64::URL_SAFE_NO_PAD.encode("节点");
    let param = b64::URL_SAFE_NO_PAD.encode("h.invalid");
    let body = b64::URL_SAFE_NO_PAD.encode(format!("::1:443:auth_aes128_md5:aes-256-cfb:http_simple:{pw}/?obfsparam={param}&remarks={remarks}&group=Zw"));
    let ssr = one(&format!("ssr://{body}"));
    assert_eq!((ssr["server"].as_str(), ssr["port"].as_u64(), ssr["name"].as_str()), (Some("::1"), Some(443), Some("节点")));
    assert_eq!((ssr["password"].as_str(), ssr["obfs-param"].as_str()), (Some("pw"), Some("h.invalid")));

    let h = one("hysteria://localhost:443?peer=s.invalid&auth=a&upmbps=10&downmbps=50&obfs=xplus&obfsParam=o&alpn=h3&insecure=1");
    assert_eq!((h["sni"].as_str(), h["auth-str"].as_str(), h["obfs"].as_str()), (Some("s.invalid"), Some("a"), Some("o")));
    assert_eq!((h["up"].as_str(), h["down"].as_str()), (Some("10"), Some("50")));

    let t = one("tuic://token-only@localhost:443?udp_relay_mode=native&disable_sni=1");
    assert_eq!(t["token"], "token-only");
    assert!(t.get("uuid").is_none());
    assert_eq!(t["disable-sni"], true);

    let m = parse("mierus://u:p@localhost?profile=m&port=6666&protocol=TCP&port=9000-9010&protocol=UDP&multiplexing=MULTIPLEXING_LOW").unwrap();
    assert_eq!(m.len(), 2);
    assert_eq!((m[0]["port"].as_u64(), m[0]["transport"].as_str()), (Some(6666), Some("TCP")));
    assert_eq!((m[1]["port-range"].as_str(), m[1].get("port")), (Some("9000-9010"), None));
    assert_eq!(m[1]["name"], "m:9000-9010/UDP");
}

#[test]
fn rejects_invalid_without_echoing_source() {
    for text in [
        "anytls://private-marker@localhost:0",
        "anytls://private-marker@localhost",
        "hy2://private-marker@localhost:-53",
        "trojan://private-marker@localhost:443?type=kcp",
        "vless://private-marker@localhost:443?security=reality",
        "ss://private-marker@localhost:9",
        "vmess://private-marker",
        "vmess://private-marker@localhost:443?type=quic",
        "socks5://private-marker@localhost:1080",
        "other://private-marker@localhost:443",
        "tuic://private-marker@:443",
    ] {
        let error = parse(text).unwrap_err().to_string();
        assert!(!error.contains("private-marker"), "{text}: {error}");
    }
}
