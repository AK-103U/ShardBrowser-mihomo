use super::{nodes::{self, Node}, subs};
use crate::space::{self, proxy::ProxyKind, Ticket};
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json,Value};
use uuid::Uuid;

pub(crate) fn is_node(v:&Value)->bool { v["kind"].as_str().is_some_and(nodes::supports) }

fn yaml_entry(v:&Value)->Result<Value>{
    let kind=v["type"].as_str().context("节点缺少 type")?.to_ascii_lowercase();
    if matches!(kind.as_str(),"socks5"|"http"|"https") {
        let host=v["server"].as_str().filter(|s|!s.is_empty() && !s.contains(char::is_whitespace)).context("服务器地址无效")?;
        let port=v["port"].as_u64().and_then(|n|u16::try_from(n).ok()).or_else(||v["port"].as_str()?.parse::<u16>().ok()).filter(|n|*n>0).context("端口无效")?;
        ensure!(v.as_object().is_some_and(|m|m.keys().all(|k|matches!(k.as_str(),"name"|"type"|"server"|"port"|"username"|"password"|"tls"))),"普通代理带有无法保留的选项");
        let tls=v.get("tls").map(|v|v.as_bool().context("tls 必须为布尔值")).transpose()?.unwrap_or(false);
        ensure!(!tls || kind!="socks5","普通 SOCKS5 不支持 TLS");
        let auth=|k:&str|->Result<&str>{Ok(v.get(k).map(|s|s.as_str().context("代理凭据必须为文本")).transpose()?.unwrap_or(""))};
        return Ok(json!({"id":Uuid::new_v4().to_string(),"kind":if tls {"https"}else{kind.as_str()},"name":v["name"].as_str().unwrap_or(host),"host":host,"port":port,"password":auth("password")?,"username":auth("username")?,"country":"","notes":""}));
    }
    Ok(json!(Node::from_value(v)?))
}

/// 能转换为 Mihomo 节点的分享链接协议，见 `links::parse`。
const LINKS: &[&str] = &["vmess","vless","trojan","ss","ssr","tuic","anytls","hysteria2","hy2","hysteria2+realm","hy2+realm","hysteria","mierus"];

pub(crate) fn parse(text:&str, fallback:ProxyKind)->Result<Vec<Value>> {
    let text=nodes::unwrap_base64(text);
    if let Some(rows)=nodes::paste(&text)? {return rows.iter().enumerate().map(|(i,v)|yaml_entry(v).map_err(|e|anyhow::anyhow!("第 {} 个节点：{e}",i+1))).collect();}
    let mut out=Vec::new();
    for (i,line) in text.lines().enumerate(){
        let line=line.trim();
        if line.is_empty() || line.starts_with('#') {continue;}
        ensure!(out.len()<10000,"代理条数过多");
        let scheme=line.split_once("://").map(|(s,_)|s.to_ascii_lowercase());
        match scheme.as_deref(){
            Some(s) if LINKS.contains(&s)=>{
                let rows=super::links::parse(line).and_then(|vs|vs.iter().map(yaml_entry).collect::<Result<Vec<_>>>()).map_err(|e|anyhow::anyhow!("第 {} 行：{e}",i+1))?;
                out.extend(rows);
            },
            Some("socks5"|"http"|"https")|None=>{
                let normalized=if let Some((s,rest))=line.split_once("://"){format!("{}://{rest}",s.to_ascii_lowercase())}else{line.into()};
                let rows=space::proxy::parse_bulk(&normalized,fallback.clone());
                ensure!(rows.len()==1 && rows[0].port!=0 && !rows[0].host.is_empty() && !rows[0].host.contains(char::is_whitespace),"第 {} 行不是有效代理",i+1);
                out.push(json!(rows[0]));
            },
            Some(other)=>bail!("第 {} 行：{}",i+1,nodes::protocol_error(other)),
        }
    }
    Ok(out)
}

fn personal(t:&Ticket)->Result<()>{ ensure!(t.team().is_none(),"Mihomo 节点目前仅在个人空间可用"); Ok(t.still()?) }
fn node(v:Value)->Result<Node>{
    let n:Node=serde_json::from_value(v).map_err(|_|anyhow::anyhow!("节点字段无效"))?;
    n.outbound()?; Ok(n)
}
pub(crate) fn save(t:&Ticket,v:Value)->Result<Value,String>{
    personal(t).map_err(subs::err)?;
    let mut n=node(v).map_err(subs::err)?;
    subs::change(t,|c|{
        if n.id.is_empty(){
            ensure!(n.subscription.is_none(),"不能手工指定订阅");
            n.id=format!("mh-{}",Uuid::new_v4()); c.nodes.push(n.clone());
        }else{
            let old=c.nodes.iter_mut().find(|x|x.id==n.id).context("节点不存在，或不能跨普通代理和节点修改类型")?;
            ensure!(old.subscription==n.subscription,"不能改变订阅归属");
            if old.subscription.is_some(){ ensure!(old.kind==n.kind && old.host==n.host && old.port==n.port && old.params==n.params,"订阅节点的连接设置只读"); }
            // 附加选项只读：同协议沿用原值，换协议后不再适用。
            n.extra=if old.kind==n.kind {old.extra.clone()} else {Default::default()};
            n.outbound()?;
            *old=n.clone();
        }
        Ok(json!(n))
    })
}
pub(crate) fn add(t:&Ticket,entries:Vec<Value>)->Result<usize,String>{
    personal(t).map_err(subs::err)?;
    if entries.len()>10000 {return Err("代理条数过多".into());}
    let selected=entries.into_iter().map(node).collect::<Result<Vec<_>>>().map_err(subs::err)?;
    subs::change(t,|c|{
        let mut known=std::collections::HashSet::new();
        let key=|n:&Node| (n.kind.clone(),n.host.clone(),n.port,n.params.clone(),n.udp.unwrap_or(true),serde_json::to_string(&n.extra).unwrap_or_default());
        known.extend(c.nodes.iter().map(key));
        let mut count=0;
        for mut n in selected {
            ensure!(n.subscription.is_none(),"不能手工指定订阅");
            if !known.insert(key(&n)){continue;}
            n.id=format!("mh-{}",Uuid::new_v4()); c.nodes.push(n); count+=1;
        }
        Ok(count)
    })
}
pub(crate) fn delete(t:&Ticket,id:&str)->Result<(),String>{
    personal(t).map_err(subs::err)?;
    subs::change(t,|c|{ let i=c.nodes.iter().position(|n|n.id==id).context("节点不存在")?; c.nodes.remove(i); Ok(()) })
}
