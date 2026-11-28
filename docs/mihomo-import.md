# 桌面代理导入

| 代理 | 在「粘贴」中可用的输入 |
| --- | --- |
| SOCKS5、HTTP、HTTPS | 带协议的地址、裸 `host:port`、普通代理 YAML。默认协议只用于没有协议的地址。 |
| AnyTLS、Hysteria2（`hy2`）、VLESS、VMess、Trojan、Shadowsocks、TUIC v5 | 节点 YAML 或协议分享链接。VMess 支持 Base64 JSON；Shadowsocks 支持基础 SIP002 链接，不支持插件。 |
| SSR、Snell、Hysteria v1、SSH、WireGuard、Mieru | 节点 YAML。SSH 仅支持密码认证；WireGuard 支持基础单对端配置，不接受外部密钥文件。 |

YAML 可以是单个映射、以 `-` 开头的节点列表，或带 `proxies:` 列表的文档。配置绑定一次只能选一个节点；多条请用代理管理页的批量导入。普通代理和 Mihomo 节点存放在不同目录，一批同时选中两类时会在写入前提示分批保存。

下面是可用于离线预览的合成节点。`port` 是入口端口，`ports` 是跳端口范围，二者分别保留：

```yaml
{ name: HY2 示例, type: hysteria2, server: relay.test, port: 23001, ports: 23001-24000, password: 'fixture: #only', sni: tls.test, up: 1000, down: 1000, skip-cert-verify: false }
```

个人空间中的 Mihomo 节点可以保存、编辑、预览或用作链路的一跳。订阅支持含节点的 YAML 或逐行的受支持分享链接；有效节点可以勾选，不能导入的项有单独说明。未接入的协议或字段不会回退成 SOCKS5。`direct`、`reject` 等策略不是代理节点。此处支持的是上表中的节点字段，不是整份 Mihomo 配置的透传。

## 验证范围

`src-tauri/tests/mihomo_personal.rs` 覆盖裸映射、缩进列表、保存重读、预览脱敏、订阅跳过项，以及由分享链接生成的真实内核配置。指定隔离版 `MIHOMO_TEST_EXE` 可单独运行 `share_protocol_configs_pass_fixed_kernel`。`mihomo -t` 只校验配置；它不会连接服务端，也不证明握手或出口可用。
