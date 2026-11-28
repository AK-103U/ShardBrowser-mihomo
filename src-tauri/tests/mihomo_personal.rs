#![allow(dead_code)]
#[path = "../src/mihomo/feed.rs"]
mod feed;
#[path = "../src/mihomo/nodes.rs"]
mod nodes;
#[path = "../src/mihomo/route.rs"]
mod route;
#[path = "../src/mihomo/runner.rs"]
mod runner;
#[path = "../src/process/tie.rs"]
mod tie;
mod process {
    pub use crate::tie::{spawn as spawn_tied, Tie};
}
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
const UUID: &str = "c59aa710-a95b-4c8d-a48f-221fd20b7a88";
fn yaml(port: u16) -> String {
    format!("external-controller: 0.0.0.0:9090\nproxies:\n  - {{ name: Local, type: vless, server: 127.0.0.1, port: {port}, uuid: {UUID} }}\n  - {{ name: Second, type: trojan, server: localhost, port: 443, password: synthetic }}\n")
}
async fn serve(response: String) -> String {
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut s, _) = listener.accept().await.unwrap();
        let mut b = [0; 2048];
        s.read(&mut b).await.unwrap();
        let _ = s.write_all(response.as_bytes()).await;
    });
    format!("http://127.0.0.1:{port}/?token=not-for-errors")
}
#[tokio::test]
async fn preview_choose_reload() {
    let body = yaml(12345);
    let url=serve(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nsubscription-userinfo: upload=3; download=4; total=10\r\n\r\n{body}",body.len())).await;
    let mut p = feed::read(&url, None).await.unwrap();
    assert_eq!(p.used_bytes, Some(7));
    assert_eq!(p.entries.len(), 2);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("catalog.json");
    let mut db = nodes::Catalog::load(&file).unwrap();
    let sub=serde_json::from_value(serde_json::json!({"id":"","name":"test","url":url,"via":null,"auto_add":false,"interval_hours":0})).unwrap();
    let sub = db.add(sub, vec![p.entries.remove(0)]).unwrap();
    db.store(&file).unwrap();
    let db = nodes::Catalog::load(&file).unwrap();
    assert_eq!(db.subscriptions.len(), 1);
    assert_eq!(db.nodes.len(), 1);
    assert_eq!(db.nodes[0].subscription.as_ref(), Some(&sub.id));
    assert!(db.nodes[0]
        .outbound()
        .unwrap()
        .get("external-controller")
        .is_none());
}
#[tokio::test]
async fn errors_hide_link_and_enforce_cap() {
    for response in [
        "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n",
        "HTTP/1.1 200 OK\r\nContent-Length: 3145728\r\n\r\n",
    ] {
        let url = serve(response.into()).await;
        let e = feed::read(&url, None).await.err().unwrap().to_string();
        assert!(!e.contains("not-for-errors"));
        assert!(!e.contains(&url));
    }
}
#[tokio::test]
#[ignore = "仅使用显式指定的隔离版内核"]
async fn actual_forward_and_stop() {
    let exe = std::fs::canonicalize(std::env::var("MIHOMO_TEST_EXE").unwrap()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let local = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = local.local_addr().unwrap();
    let node = nodes::parse(yaml(addr.port()).as_bytes())
        .unwrap()
        .remove(0);
    let route = route::Route::single(&node).unwrap();
    let mut run = Some(
        runner::launch(&exe, dir.path(), Some(&route))
            .await
            .unwrap(),
    );
    let port = run.as_ref().unwrap().port.unwrap();
    assert_ne!(port, addr.port());
    let remote = tokio::spawn(async move {
        let (mut s, _) = local.accept().await.unwrap();
        let mut head = [0u8; 18];
        s.read_exact(&mut head).await.unwrap();
        assert_eq!(head[0], 0);
        assert_eq!(
            &head[1..17],
            uuid::Uuid::parse_str(UUID).unwrap().as_bytes()
        );
        let mut extra = vec![0; head[17] as usize];
        s.read_exact(&mut extra).await.unwrap();
        let mut dst = [0; 8];
        s.read_exact(&mut dst).await.unwrap();
        assert_eq!(dst, [1, 0, 80, 1, 192, 0, 2, 1]);
        let mut req = vec![];
        while !req.ends_with(b"\r\n\r\n") {
            req.push(s.read_u8().await.unwrap());
            assert!(req.len() < 4096);
        }
        assert!(req.starts_with(b"GET /fixture "));
        s.write_all(
            b"\x00\x00HTTP/1.1 200 OK\r\nContent-Length: 7\r\nConnection: close\r\n\r\nviaNode",
        )
        .await
        .unwrap();
        local
    });
    let mut s = tokio::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
        .await
        .unwrap();
    let reply = tokio::time::timeout(Duration::from_secs(5), async {
        s.write_all(&[5, 1, 0]).await.unwrap();
        let mut hello = [0; 2];
        s.read_exact(&mut hello).await.unwrap();
        assert_eq!(hello, [5, 0]);
        s.write_all(&[5, 1, 0, 1, 192, 0, 2, 1, 0, 80])
            .await
            .unwrap();
        let mut ack = [0; 10];
        s.read_exact(&mut ack).await.unwrap();
        assert_eq!(&ack[..4], &[5, 0, 0, 1]);
        s.write_all(b"GET /fixture HTTP/1.0\r\n\r\n").await.unwrap();
        let mut response = vec![];
        s.read_to_end(&mut response).await.unwrap();
        response
    })
    .await
    .expect("SOCKS5 往返超时");
    let local = tokio::time::timeout(Duration::from_secs(2), remote)
        .await
        .expect("测试节点没有收到本地转发")
        .unwrap();
    assert!(reply.ends_with(b"\r\n\r\nviaNode"));
    runner::stop(&mut run).await.unwrap();
    assert!(run.is_none());
    assert!(
        tokio::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
            .await
            .is_err()
    );
    assert!(tokio::net::TcpStream::connect(local.local_addr().unwrap())
        .await
        .is_ok());
}

#[tokio::test]
#[ignore = "需要显式指定的隔离版内核和临时测试证书"]
async fn trojan_test_while_standby() {
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
    use sha2::{Digest, Sha224};
    let exe = std::fs::canonicalize(std::env::var("MIHOMO_TEST_EXE").unwrap()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut idle = Some(runner::launch(&exe, dir.path(), None).await.unwrap());
    assert!(idle.as_ref().unwrap().port.is_none());
    let cert = std::fs::read(std::env::var("MIHOMO_TEST_CERT_DER").unwrap()).unwrap();
    let key = std::fs::read(std::env::var("MIHOMO_TEST_KEY_DER").unwrap()).unwrap();
    let tls = rustls::ServerConfig::builder_with_provider(
        rustls::crypto::ring::default_provider().into(),
    )
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![CertificateDer::from(cert)],
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key)),
    )
    .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(std::sync::Arc::new(tls));
    let endpoint = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream = endpoint.local_addr().unwrap().port();
    let entry = serde_json::json!({"id":"", "name":"offline", "kind":"trojan", "host":"127.0.0.1", "port":upstream, "params":{"password":"offline-test","skip_cert":"true","sni":"localhost"}});
    let n: nodes::Node = serde_json::from_value(entry).unwrap();
    let route = route::Route::single(&n).unwrap();
    let mut test = Some(
        runner::launch(&exe, dir.path(), Some(&route))
            .await
            .unwrap(),
    );
    let port = test.as_ref().unwrap().port.unwrap();
    let server = tokio::spawn(async move {
        let (s, _) = endpoint.accept().await.unwrap();
        let mut s = acceptor.accept(s).await.unwrap();
        let mut auth = [0; 58];
        s.read_exact(&mut auth).await.unwrap();
        assert_eq!(
            auth.as_slice(),
            format!("{:x}\r\n", Sha224::digest(b"offline-test")).as_bytes()
        );
        let mut dst = [0; 10];
        s.read_exact(&mut dst).await.unwrap();
        assert_eq!(dst, [1, 1, 192, 0, 2, 1, 0, 80, 13, 10]);
        let mut head = vec![];
        while !head.ends_with(b"\r\n\r\n") {
            head.push(s.read_u8().await.unwrap());
            assert!(head.len() < 8192);
        }
        assert!(head.starts_with(b"GET /check "));
        s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\ntrojan")
            .await
            .unwrap();
        s.shutdown().await.unwrap();
    });
    let c = reqwest::Client::builder()
        .no_proxy()
        .proxy(reqwest::Proxy::all(format!("socks5h://127.0.0.1:{port}")).unwrap())
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let body = c
        .get("http://192.0.2.1/check")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(body, "trojan");
    server.await.unwrap();
    runner::stop(&mut test).await.unwrap();
    runner::refresh(&mut idle).unwrap();
    assert!(idle.is_some());
    assert!(
        tokio::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
            .await
            .is_err()
    );
    runner::stop(&mut idle).await.unwrap();
}

fn chain(ids: &[&str]) -> route::Chain {
    serde_json::from_value(serde_json::json!({"id":"mh-chain-test","name":"fixture","hops":ids}))
        .unwrap()
}

#[test]
fn chain_catalog_order_limits_and_masking() {
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("catalog.json");
    std::fs::write(&path, br#"{"subscriptions":[],"nodes":[]}"#).unwrap();
    let mut c = nodes::Catalog::load(&path).unwrap();
    assert!(c.chains.is_empty());
    c.chains.push(chain(&["second", "first"]));
    c.store(&path).unwrap();
    let c = nodes::Catalog::load(&path).unwrap();
    let s = &c.chains[0];
    assert_eq!(s.hops, ["second", "first"]);
    let r = s
        .resolve(3, |id| {
            Ok(json!({"type":"http","server":id,"password":"fixture-secret"}))
        })
        .unwrap();
    let config = route::config(Some(&r), "test");
    assert_eq!(config["proxies"][0]["server"], "second");
    assert_eq!(config["proxies"][1]["server"], "first");
    assert_eq!(
        config["proxies"][1]["dialer-proxy"],
        config["proxies"][0]["name"]
    );
    assert!(!route::preview(&r, false)
        .unwrap()
        .contains("fixture-secret"));
    assert!(route::preview(&r, true).unwrap().contains("fixture-secret"));
    for bad in [
        vec!["one"],
        vec!["one", "one"],
        vec!["one", "mh-chain-test"],
        vec!["one", "two", "three", "four"],
    ] {
        assert!(chain(&bad).resolve(3, |_| Ok(json!({}))).is_err());
    }
    let e = s
        .resolve(3, |id| {
            if id == "first" {
                anyhow::bail!("不存在")
            } else {
                Ok(json!({}))
            }
        })
        .err()
        .unwrap();
    assert!(e.to_string().contains("第 2 跳"));
}

async fn read_head(s: &mut tokio::net::TcpStream) -> String {
    let mut bytes = vec![];
    while !bytes.ends_with(b"\r\n\r\n") {
        bytes.push(s.read_u8().await.unwrap());
        assert!(bytes.len() < 8192);
    }
    String::from_utf8(bytes).unwrap()
}

#[tokio::test]
#[ignore = "仅使用显式指定的隔离版内核"]
async fn actual_chain_uses_both_hops_in_order() {
    use serde_json::json;
    use tokio::net::TcpStream;
    let exe = std::fs::canonicalize(std::env::var("MIHOMO_TEST_EXE").unwrap()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let first = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let a = first.local_addr().unwrap();
    let last = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let b = last.local_addr().unwrap();
    let route=chain(&["first","last"]).resolve(3,|id|Ok(json!({"type":"http","server":"127.0.0.1","port":if id=="first"{a.port()}else{b.port()}}))).unwrap();
    let mut owned = Some(
        runner::launch(&exe, dir.path(), Some(&route))
            .await
            .unwrap(),
    );
    let port = owned.as_ref().unwrap().port.unwrap();
    let first_task = tokio::spawn(async move {
        let (mut inbound, _) = first.accept().await.unwrap();
        let req = read_head(&mut inbound).await;
        assert!(
            req.starts_with(&format!("CONNECT {b} HTTP/1.")),
            "第一跳没有拨第二跳"
        );
        let mut outbound = TcpStream::connect(b).await.unwrap();
        inbound.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
        let _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
    });
    let exit_task = tokio::spawn(async move {
        let (mut inbound, _) = last.accept().await.unwrap();
        let req = read_head(&mut inbound).await;
        assert!(
            req.starts_with("CONNECT 192.0.2.1:80 HTTP/1."),
            "出口没收到最终目标"
        );
        inbound.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
        assert!(read_head(&mut inbound).await.starts_with("GET /order "));
        inbound
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nAtoB!")
            .await
            .unwrap();
    });
    let c = reqwest::Client::builder()
        .no_proxy()
        .proxy(reqwest::Proxy::all(format!("socks5h://127.0.0.1:{port}")).unwrap())
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let response = c
        .get("http://192.0.2.1/order")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(response, "AtoB!");
    runner::stop(&mut owned).await.unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        first_task.await.unwrap();
        exit_task.await.unwrap();
    })
    .await
    .unwrap();
}
