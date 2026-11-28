use crate::{launch, process::Tracker, settings, store};
use anyhow::{ensure, Context, Result};
use serde_json::json;
use std::{fs, path::PathBuf, time::Duration};
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::{TcpListener, TcpStream}, time::timeout};

async fn head(s: &mut TcpStream) -> Result<String> {
    let mut b = Vec::new();
    while !b.ends_with(b"\r\n\r\n") {
        ensure!(b.len() < 16384, "header too long");
        b.push(s.read_u8().await?);
    }
    Ok(String::from_utf8(b)?)
}

#[tokio::test]
#[ignore = "需要显式指定隔离版 ShardX 和 Mihomo"]
async fn browser_uses_saved_chain_and_releases_listener() -> Result<()> {
    let _root = store::test_root("browser-chain");
    let browser = PathBuf::from(std::env::var("SHARDX_TEST_EXE")?);
    let exe = PathBuf::from(std::env::var("MIHOMO_TEST_EXE")?);
    let slot = uuid::Uuid::new_v4();
    let component = super::root()?;
    let dir = component.join(slot.to_string());
    fs::create_dir_all(&dir)?;
    fs::copy(&exe, dir.join(if cfg!(windows) { "mihomo.exe" } else { "mihomo" }))?;
    fs::write(component.join("current.json"), json!({"slot":slot,"version":"fixture"}).to_string())?;
    let a = TcpListener::bind("127.0.0.1:0").await?;
    let b = TcpListener::bind("127.0.0.1:0").await?;
    let (first,last) = (a.local_addr()?,b.local_addr()?);
    let id = "browser-chain-test";
    let chain = "mh-chain-test";
    fs::write(store::proxies_path()?, json!({"proxies":[
        {"id":"a","name":"a","kind":"http","host":"127.0.0.1","port":first.port()},
        {"id":"b","name":"b","kind":"http","host":"127.0.0.1","port":last.port()}
    ]}).to_string())?;
    let file = store::local_root()?.join("mihomo-nodes.json");
    fs::write(&file, json!({"nodes":[],"subscriptions":[],"chains":[]}).to_string())?;
    fs::write(store::profiles_dir()?.join(format!("{id}.json")),json!({"name":id,"_meta":{"id":id,"proxy_id":chain}}).to_string())?;
    let missing = launch::launch_with(browser.clone(), id, false).await.err().context("missing route launched")?;
    ensure!(missing.to_string().contains("已删除") && !Tracker::shared().is_running(id));
    fs::write(&file, json!({"nodes":[],"subscriptions":[],"chains":[{"id":chain,"name":"ab","hops":["a","b"]}]}).to_string())?;
    let token = uuid::Uuid::new_v4().simple().to_string();
    let mut s = settings::load()?;
    s.geo_custom_url = Some("http://192.0.2.1/geo".into());
    s.extra_args = format!("--disable-background-networking --disable-sync --disable-component-update --no-default-browser-check http://192.0.2.1/{token}");
    settings::save(&s)?;
    tokio::spawn(async move {
        while let Ok((mut incoming,_)) = a.accept().await {
            tokio::spawn(async move {
                ensure!(head(&mut incoming).await?.starts_with(&format!("CONNECT {last} HTTP/")));
                let mut out = TcpStream::connect(last).await?;
                incoming.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await?;
                tokio::io::copy_bidirectional(&mut incoming,&mut out).await?;
                Ok::<_, anyhow::Error>(())
            });
        }
    });
    let (tx, mut rx) = tokio::sync::mpsc::channel(4);
    tokio::spawn(async move {
        while let Ok((mut s,_)) = b.accept().await {
            let token = token.clone(); let tx = tx.clone();
            tokio::spawn(async move {
                ensure!(head(&mut s).await?.starts_with("CONNECT 192.0.2.1:80 HTTP/"));
                s.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await?;
                let request = head(&mut s).await?;
                let page = request.starts_with(&format!("GET /{token} HTTP/"));
                let body = if page {"<title>via A and B</title>"} else {"192.0.2.2"};
                s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len()).as_bytes()).await?;
                if page { let _ = tx.try_send(()); }
                Ok::<_, anyhow::Error>(())
            });
        }
    });
    let outcome = launch::launch_with(browser, id, false).await?;
    let ports = super::status().1;
    let page = timeout(Duration::from_secs(20),rx.recv()).await;
    let stopped = Tracker::shared().kill(id).await?;
    timeout(Duration::from_secs(20), async { while Tracker::shared().is_running(id) {tokio::time::sleep(Duration::from_millis(50)).await;} }).await?;
    ensure!(stopped && outcome.pid != 0 && matches!(page,Ok(Some(()))), "browser did not fetch the fixture through the chain");
    let port = ports.iter().find(|p| p["profile_id"] == id).and_then(|p| p["port"].as_u64()).context("missing profile port")?;
    ensure!(super::status().0 == 0 && TcpStream::connect((std::net::Ipv4Addr::LOCALHOST,port as u16)).await.is_err());
    Ok(())
}
