use super::route::{config as make_config, Route};
use crate::process::{spawn_tied, Tie};
use anyhow::{ensure, Context, Result};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::{Child, Command},
    sync::Mutex,
};

pub struct Run {
    pub id: Option<String>,
    pub port: Option<u16>,
    child: Child,
    _tie: Tie,
    _dir: tempfile::TempDir,
}
pub static RUN: Mutex<Option<Run>> = Mutex::const_new(None);
impl Run {
    pub fn alive(&mut self) -> Result<bool> {
        Ok(self.child.try_wait()?.is_none())
    }
}
pub fn refresh(run: &mut Option<Run>) -> Result<()> {
    if let Some(r) = run {
        if r.child.try_wait()?.is_some() {
            *run = None;
        }
    }
    Ok(())
}
pub async fn stop(run: &mut Option<Run>) -> Result<()> {
    refresh(run)?;
    if let Some(r) = run {
        r.child.kill().await?;
    }
    *run = None;
    Ok(())
}
pub async fn launch(exe: &Path, root: &Path, route: Option<&Route>) -> Result<Run> {
    let dir = tempfile::Builder::new().prefix("run-").tempdir_in(root)?;
    let config = tempfile::NamedTempFile::new_in(dir.path())?;
    let listener = format!("manual-{}", uuid::Uuid::new_v4());
    let cfg = make_config(route, &listener);
    serde_json::to_writer(config.as_file(), &cfg)?;
    let mut cmd = Command::new(exe);
    cmd.arg("-d")
        .arg(dir.path())
        .arg("-f")
        .arg(config.path())
        .current_dir(dir.path())
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let (mut child, tie) = spawn_tied(cmd).await?;
    let mut lines = BufReader::new(child.stdout.take().context("无内核输出")?).lines();
    let prefix = format!(" level=info msg=\"SOCKS[{listener}] proxy listening at: 127.0.0.1:");
    let ready = tokio::time::timeout(Duration::from_secs(8), async {
        while let Some(line) = lines.next_line().await? {
            if route.is_none() && line.contains(" level=info msg=\"Initial configuration complete,")
            {
                return Ok(None);
            }
            if let Some((_, s)) = line.split_once(&prefix) {
                if let Some(port) = s
                    .strip_suffix('"')
                    .and_then(|s| s.parse::<u16>().ok())
                    .filter(|p| *p != 0)
                {
                    return Ok(Some(port));
                }
            }
        }
        anyhow::bail!("内核未建立监听，请检查节点配置");
    })
    .await;
    let port = match ready {
        Ok(Ok(p)) => p,
        failed => {
            let _ = child.kill().await;
            return Err(match failed {
                Ok(Err(e)) => e,
                _ => anyhow::anyhow!("内核启动超时"),
            });
        }
    };
    // v1.19.34 先报告监听端口，再开放转发；过早连接会被内核中止。
    tokio::time::sleep(Duration::from_millis(400)).await;
    ensure!(child.try_wait()?.is_none(), "内核已退出");
    drop(config);
    tokio::spawn(async move { while let Ok(Some(_)) = lines.next_line().await {} });
    Ok(Run {
        id: route.map(|r| r.id.clone()),
        port,
        child,
        _tie: tie,
        _dir: dir,
    })
}
