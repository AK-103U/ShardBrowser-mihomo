# 桌面代理导入

| 代理 | 在「粘贴」中可用的输入 |
| --- | --- |
| SOCKS5、HTTP、HTTPS | 带协议的地址、裸 `host:port`、普通代理 YAML。默认协议只用于没有协议的地址。 |
| AnyTLS、Hysteria2（`hy2`）、VLESS、VMess、Trojan、Shadowsocks、TUIC | 节点 YAML 或协议分享链接，见下文“分享链接”。 |
| SSR、Snell、Hysteria v1、SSH、WireGuard、Mieru | 节点 YAML；SSR、Hysteria v1（`hysteria://`）和 Mieru（`mierus://`）也接受分享链接。SSH 须有密码。 |

YAML 可以是单个映射、以 `-` 开头的节点列表，或带 `proxies:` 列表的文档；锚点和 `<<` 合并键会先展开。只有 `proxy-providers` 而没有 `proxies` 的文档会提示它引用的是外部节点集。配置绑定一次只能选一个节点；多条请用代理管理页的批量导入。普通代理和 Mihomo 节点存放在不同目录，一批同时选中两类时会在写入前提示分批保存。

下面是可用于离线预览的合成节点。`port` 是入口端口，`ports` 是跳端口范围，二者分别保留：

```yaml
{ name: HY2 示例, type: hysteria2, server: relay.test, port: 23001, ports: 23001-24000, password: 'fixture: #only', sni: tls.test, up: 1000, down: 1000, skip-cert-verify: false }
```

## 订阅

订阅正文和粘贴内容按同一套规则识别：

1. 整段 Base64（v2rayN、3x-ui 等面板的默认格式）。可以折行，标准或 URL 安全字母表均可；解出的内容须含链接，否则按原文处理。
2. Clash/Mihomo YAML。
3. 逐行的分享链接。不含 `://` 的行（流量、到期提示等）直接忽略，与 Mihomo 相同。

返回网页（HTML）的地址会提示“不是节点列表”。有效节点可以勾选，不能导入的项单独列出原因，原因中不含凭据。`direct`、`reject` 等策略不是代理节点。

## 节点字段：原样保留

编辑表单只列常用字段。导入时其余字段（`tfo`、`ech-opts`、`smux`、额外的请求头、未来新增的选项等）原样保存在节点的 `extra` 里，生成配置时并入，表单中的字段优先。这些字段在编辑框里只列名称、不能修改，值在“Mihomo 配置”预览中查看（默认遮盖）。换协议后它们不再适用，会被丢弃。

只有会破坏本地链路或依赖本机文件的字段整条拒绝：

- `dialer-proxy`、`interface-name`、`routing-mark`：会绕开 ShardBrowser 的链路；
- `certificate`、`private-key`、`ca` 写成文件路径（内联 PEM 可以；WireGuard 顶层的 `private-key` 是密钥本身，不受此限）；
- `fingerprint` 不是 SHA-256 十六进制（Mihomo 会拒绝整份配置）；
- 缺少协议凭据，或传输方式不是 `tcp`、`ws`、`http`、`h2`、`grpc`、`xhttp`。

类型宽松读取：`"443"` 视为端口，`"true"`/`"false"` 视为布尔值。

## 分享链接

解析语义与 Mihomo 的 `converter.go` 一致：未知参数忽略，同名参数取第一个，查询值中的 `+` 视为空格。另外兼容各客户端的写法：

- 别名：`peer`/`servername`→SNI，`allowInsecure`/`allow_insecure`/`insecure`→跳过证书验证，`mport`/`ports`→跳端口，`upmbps`/`downmbps`，`obfs_password`，`serviceName`/`service_name` 等。
- 证书固定：`pinSHA256`、`pinnedPeerCertSha256`、`pcs` 可以是十六进制（可带冒号）或 Base64，统一转换为 Mihomo 需要的十六进制。
- 传输：`ws`（路径中的 `?ed=` 转为早期数据）、`httpupgrade`、`grpc`、`h2`/`http`、`tcp` + `headerType=http`、VLESS 的 `xhttp`（含 `extra` JSON）。
- VMess：v2rayN 的 Base64 JSON，以及 `vmess://uuid@host:port?…` 形式。
- Shadowsocks：SIP002（明文或 Base64 用户信息）、整段 Base64 的旧格式、`obfs-local`/`simple-obfs`、`v2ray-plugin`、`uot`。其他插件不支持。
- Hysteria2 Realm（`hy2+realm://`）、TUIC v4 token、Mieru 多端口展开为多个节点。

`socks5://`、`http://` 等普通代理链接请在代理列表中单独添加。

## 验证范围

- `src-tauri/src/mihomo/links/tests.rs`、`nodes/tests.rs`：各客户端写法、整段 Base64、保留字段、拦截项和序列化往返，均为合成数据。
- `src-tauri/tests/mihomo_personal.rs` 覆盖裸映射、缩进列表、保存重读、预览脱敏、订阅跳过项，以及由分享链接生成的真实内核配置。指定隔离版 `MIHOMO_TEST_EXE` 可单独运行 `share_protocol_configs_pass_fixed_kernel`。
- 真实订阅只在本机核对：把订阅正文存到仓库外，设置 `SB_SUB_FILES`（分号分隔的文件路径）和 `SB_MIHOMO`，运行被忽略的 `local_subscriptions_pass_mihomo_test`。订阅地址和正文不要提交。

`mihomo -t` 只校验配置；它不会连接服务端，也不证明握手或出口可用。
