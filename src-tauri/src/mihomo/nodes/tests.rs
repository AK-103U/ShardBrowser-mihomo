use super::*;

const UUID: &str = "2f6247e7-8149-47d9-b7e5-73cf37b74657";

fn node(v: Value) -> Node {
    Node::parse(&v).unwrap_or_else(|e| panic!("{v}: {e}"))
}

#[test]
fn base64_bodies_with_wrapping_and_status_lines() {
    let links = format!(
        "STATUS=剩余流量 10GB\r\nvless://{UUID}@localhost:443?security=tls&sni=a.invalid#one\r\ntrojan://pw@localhost:8443#two\r\n\r\n"
    );
    let encoded = b64::STANDARD.encode(&links);
    // 有的面板每 76 个字符折行。
    let wrapped: String = encoded.as_bytes().chunks(76).map(|c| std::str::from_utf8(c).unwrap()).collect::<Vec<_>>().join("\n");
    for body in [links.clone(), encoded, wrapped, b64::URL_SAFE_NO_PAD.encode(&links)] {
        let (nodes, skipped) = subscription(body.as_bytes()).unwrap();
        assert_eq!(nodes.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["one", "two"]);
        assert!(skipped.is_empty(), "{skipped:?}");
    }
}

#[test]
fn rejects_web_pages_and_empty_bodies() {
    assert!(subscription(b"<!DOCTYPE html><html></html>").is_err());
    assert!(subscription(b"\n\n").is_err());
    assert!(subscription(b"proxy-providers:\n  p: {type: http, url: x}\n").is_err());
}

#[test]
fn yaml_keeps_unmodelled_fields() {
    let yaml = format!(r#"
mixed-port: 7890
base: &base {{udp: true, tfo: true}}
proxies:
  - {{name: a, type: anytls, server: localhost, port: "443", password: pw, sni: s.invalid, servername: s.invalid, client-fingerprint: chrome, skip-cert-verify: "true", country: US}}
  - {{<<: *base, name: h, type: hysteria2, server: localhost, port: 443, password: pw, auth: pw, ech-opts: {{enable: true, config: AAAA}}}}
  - {{name: v, type: vless, server: localhost, port: 443, uuid: {UUID}, alterId: 0, cipher: auto, tls: true, network: ws, ws-opts: {{path: /w, headers: {{Host: h.invalid, User-Agent: ua}}}}, http-opts: {{}}, smux: {{enabled: true}}}}
  - {{name: s, type: ss, server: localhost, port: 8388, cipher: aes-128-gcm, password: pw, plugin: obfs, plugin-opts: {{mode: tls, host: h.invalid}}}}
  - {{name: x, type: vless, server: localhost, port: 443, uuid: {UUID}, tls: true, network: xhttp, xhttp-opts: {{path: /x, mode: auto}}}}
"#);
    let (nodes, skipped) = subscription(yaml.as_bytes()).unwrap();
    assert!(skipped.is_empty(), "{skipped:?}");
    let [a, h, v, s, x] = &nodes[..] else { panic!("{}", nodes.len()) };
    assert_eq!(a.params["sni"], "s.invalid");
    assert_eq!(a.params["skip_cert"], "true");
    assert_eq!(a.extra, *json!({"servername":"s.invalid","country":"US"}).as_object().unwrap());
    let out = a.outbound().unwrap();
    assert_eq!((out["port"].as_u64(), out["skip-cert-verify"].as_bool()), (Some(443), Some(true)));

    assert_eq!(h.udp, Some(true));
    assert_eq!(h.extra["tfo"], true);
    assert_eq!(h.outbound().unwrap()["ech-opts"], json!({"enable":true,"config":"AAAA"}));

    assert_eq!((v.params["path"].as_str(), v.params["ws_host"].as_str()), ("/w", "h.invalid"));
    assert_eq!(v.extra["ws-opts"], json!({"headers":{"User-Agent":"ua"}}));
    let out = v.outbound().unwrap();
    assert_eq!(out["ws-opts"], json!({"path":"/w","headers":{"Host":"h.invalid","User-Agent":"ua"}}));
    assert_eq!(out["http-opts"], json!({}));

    assert_eq!(s.outbound().unwrap()["plugin-opts"]["mode"], "tls");
    assert_eq!(x.outbound().unwrap()["xhttp-opts"]["mode"], "auto");
}

#[test]
fn params_win_over_extra_and_survive_serde() {
    let mut n = node(json!({"name":"v","type":"vless","server":"localhost","port":443,"uuid":UUID,"tls":true,"servername":"old.invalid","ws-opts":{"headers":{"User-Agent":"ua"}},"network":"ws"}));
    n.params.insert("sni".into(), "new.invalid".into());
    n.params.insert("ws_host".into(), "h.invalid".into());
    let out = n.outbound().unwrap();
    assert_eq!(out["servername"], "new.invalid");
    assert_eq!(out["ws-opts"]["headers"], json!({"Host":"h.invalid","User-Agent":"ua"}));
    let back: Node = serde_json::from_value(json!(n)).unwrap();
    assert_eq!(back.outbound().unwrap(), out);
    // 旧版保存的节点没有 extra 字段。
    let mut old = json!(n);
    old.as_object_mut().unwrap().remove("extra");
    assert!(serde_json::from_value::<Node>(old).unwrap().extra.is_empty());
}

#[test]
fn blocks_routing_overrides_and_local_files() {
    let base = json!({"name":"t","type":"trojan","server":"localhost","port":443,"password":"pw"});
    for (key, value) in [
        ("dialer-proxy", json!("DIRECT")),
        ("interface-name", json!("eth0")),
        ("routing-mark", json!(1)),
        ("certificate", json!("/etc/client.pem")),
        ("private-key", json!("C:\\keys\\client.key")),
    ] {
        let mut v = base.clone();
        v[key] = value;
        assert!(Node::parse(&v).is_err(), "{key}");
    }
    let mut plugin = json!({"name":"s","type":"ss","server":"localhost","port":8388,"cipher":"aes-128-gcm","password":"pw","plugin":"v2ray-plugin"});
    plugin["plugin-opts"] = json!({"mode":"websocket","certificate":"client.pem"});
    assert!(Node::parse(&plugin).is_err());
    let mut pem = base.clone();
    pem["certificate"] = json!("-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n");
    node(pem);
    // 篡改的 extra 不能覆盖节点自身字段，也不能绕过拦截。
    let mut n = node(base);
    n.extra.insert("server".into(), json!("elsewhere.invalid"));
    assert!(n.outbound().is_err());
    n.extra.remove("server");
    n.extra.insert("dialer-proxy".into(), json!("DIRECT"));
    assert!(n.outbound().is_err());
}

#[test]
fn skips_unusable_nodes_with_reasons() {
    let yaml = format!(r#"
proxies:
  - {{name: ok, type: trojan, server: localhost, port: 443, password: pw}}
  - {{name: kcp, type: vmess, server: localhost, port: 443, uuid: {UUID}, network: kcp}}
  - {{name: socks, type: socks5, server: localhost, port: 1080}}
  - {{name: nopw, type: trojan, server: localhost, port: 443}}
"#);
    let (nodes, skipped) = subscription(yaml.as_bytes()).unwrap();
    assert_eq!(nodes.len(), 1);
    assert_eq!(skipped.len(), 3);
    assert!(skipped.iter().all(|s| !s.contains("localhost")));
}

#[test]
fn share_links_become_nodes() {
    let links = [
        format!("vless://{UUID}@localhost:443?encryption=none&flow=xtls-rprx-vision&security=reality&sni=a.invalid&fp=firefox&pbk=PUBLIC&sid=ab&spx=%2F&type=tcp#r"),
        "hy2://pw@localhost:443?security=tls&insecure=1&mport=20000-30000&alpn=h3#h".into(),
        "anytls://pw@localhost:443?security=tls&type=tcp&fp=chrome&alpn=h2%2Chttp%2F1.1#a".into(),
        "trojan://pw@localhost:443?peer=p.invalid&type=ws&path=%2Fws#t".into(),
        format!("vless://{UUID}@localhost:443?type=xhttp&mode=auto&security=tls#x"),
        "hysteria://localhost:443?auth=a&upmbps=10&downmbps=50#h1".into(),
        "mierus://u:p@localhost?port=6666&protocol=TCP#m".into(),
        "tuic://token@localhost:443#t4".into(),
    ];
    let (nodes, skipped) = subscription(links.join("\n").as_bytes()).unwrap();
    assert!(skipped.is_empty(), "{skipped:?}");
    assert_eq!(nodes.len(), links.len());
    let r = &nodes[0];
    assert_eq!((r.params["security"].as_str(), r.params["fp"].as_str(), r.params["pbk"].as_str()), ("reality", "firefox", "PUBLIC"));
    assert_eq!(r.extra["xudp"], true);
    assert_eq!(nodes[1].params["ports"], "20000-30000");
    assert_eq!(nodes[3].params["path"], "/ws");
    for n in &nodes {
        n.outbound().unwrap();
    }
}

/// 本地核对真实订阅：订阅正文放在仓库外，链接不进 git。
/// `SB_SUB_FILES` 为以分号分隔的文件路径，`SB_MIHOMO` 为 mihomo 可执行文件；
/// 设置 `SB_OUT` 时生成的配置写到该目录，便于对比。
#[test]
#[ignore = "needs SB_SUB_FILES and SB_MIHOMO"]
fn local_subscriptions_pass_mihomo_test() {
    let files = std::env::var("SB_SUB_FILES").expect("SB_SUB_FILES");
    let mihomo = std::env::var("SB_MIHOMO").expect("SB_MIHOMO");
    let temp = tempfile::tempdir().unwrap();
    let dir = std::env::var_os("SB_OUT").map(std::path::PathBuf::from).unwrap_or_else(|| temp.path().into());
    for (i, file) in files.split(';').filter(|f| !f.is_empty()).enumerate() {
        let (nodes, skipped) = subscription(&fs::read(file).unwrap()).unwrap();
        println!("#{i}: {} 个节点，跳过 {} 个", nodes.len(), skipped.len());
        for s in &skipped {
            println!("  跳过 {s}");
        }
        let proxies: Vec<Value> = nodes
            .iter()
            .enumerate()
            .map(|(j, n)| {
                let mut v = n.outbound().unwrap();
                v["name"] = json!(if j == 0 { "selected".to_string() } else { format!("n{j}") });
                v
            })
            .collect();
        let cfg = json!({"rules":["MATCH,selected"],"dns":{"enable":false},"proxies":proxies});
        let path = dir.join(format!("c{i}.yaml"));
        fs::write(&path, serde_yaml_ng::to_string(&cfg).unwrap()).unwrap();
        let out = std::process::Command::new(&mihomo).arg("-t").arg("-d").arg(&dir).arg("-f").arg(&path).output().unwrap();
        let log = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "#{i}: {}", log.lines().filter(|l| l.contains("error")).collect::<Vec<_>>().join("\n"));
    }
}
