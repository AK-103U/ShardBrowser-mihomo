import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { parseClashYaml } from "./nodeYaml.ts";
import { sameProxy } from "../../entities/proxy/lib/identity.ts";
import { NODE_KINDS, SHARE_KINDS, isYamlNodeKind, privateNodeParam } from "../../entities/proxy/lib/kinds.ts";

test("前端展示的分享链接与 YAML 协议须与桌面端目录分别一致", () => {
  function catalog(file: string, name: string): string[] {
    const src = readFileSync(new URL(`../../../src-tauri/src/mihomo/${file}.rs`, import.meta.url), "utf8");
    const body = src.split(`const ${name}:`)[1]?.split(';', 1)[0];
    assert.ok(body, `找不到 Rust 协议目录 ${file}::${name}`);
    return [...body.matchAll(/"([\w-]+)"/g)].map((m) => m[1]).sort();
  }
  assert.deepEqual([...SHARE_KINDS].sort(), catalog("nodes", "TYPES"));
  assert.deepEqual(NODE_KINDS.filter(isYamlNodeKind).sort(), catalog("extra", "KINDS"));
});

const params = { password: "offline, #fixture", ports: "23001-24000", up: "1000", down: "1000", sni: "node.invalid", skip_cert: "true" };
const block = `name: QA\ntype: hysteria2\nserver: node.invalid\nport: 23001\npassword: 'offline, #fixture'\nports: 23001-24000\nup: 1000\ndown: 1000\nsni: node.invalid\nskip-cert-verify: true`;
const list = (n: number) => Array.from({ length: n }, (_, i) => `  - ${block.replace("QA", `QA${i}`).replace(/\n/g, "\n    ")}`).join("\n");

test("单映射、缩进列表和订阅文档保留节点数量及字段", () => {
  for (const [input, n] of [[block, 1], [list(3), 3], [list(2), 2], [`proxies:\n${list(3)}`, 3]] as const) {
    const rows = parseClashYaml(input);
    assert.equal(rows?.length, n);
    for (const row of rows!) {
      assert.equal(row.kind, "hysteria2"); assert.equal(row.port, 23001); assert.deepEqual(row.params, params);
    }
  }
});

test("AnyTLS 保留会话和 ALPN，不凭空添加限速或跳过证书验证", () => {
  const [row] = parseClashYaml('  {type: anytls, server: node.invalid, port: 443, password: sample, alpn: [h2, http/1.1], min-idle-session: 2}')!;
  assert.deepEqual(row.params, { password: "sample", alpn: "h2,http/1.1", min_idle_session: "2" });
});

test("未知协议或格式错误不给出部分结果，也不回显凭据", () => {
  for (const input of [list(2).replace("hysteria2", "not-a-protocol"), `${block}\nextra: [`, block.replace("23001-24000", "0-20")]) {
    assert.throws(() => parseClashYaml(input), (e: Error) => !e.message.includes("offline"));
  }
  assert.equal(parseClashYaml("localhost:8080"), null);
  assert.equal(parseClashYaml("anytls://fixture@localhost:443"), null);
});

test("读不懂的字段原样留在 extra，绕开本地链路的字段整条拒绝", () => {
  const [row] = parseClashYaml([
    "{type: vless, server: node.invalid, port: 443, uuid: fixture, tls: true, tfo: true, network: xhttp,",
    " skip-cert-verify: 'true', ws-opts: {path: /w, headers: {Host: h.invalid, User-Agent: ua}}, smux: {enabled: true}}",
  ].join(""))!;
  assert.equal(row.params?.network, "xhttp");
  assert.equal(row.params?.skip_cert, "true");
  assert.equal(row.params?.ws_host, "h.invalid");
  assert.deepEqual(row.extra, { tfo: true, "ws-opts": { headers: { "User-Agent": "ua" } }, smux: { enabled: true } });
  assert.throws(() => parseClashYaml(`${block}\ndialer-proxy: DIRECT`));
});

test("身份比较不依赖键顺序，但区分凭据和 UDP", () => {
  const [row] = parseClashYaml(block)!;
  assert.equal(sameProxy(row, { ...row, params: Object.fromEntries(Object.entries(params).reverse()) }), true);
  assert.equal(sameProxy(row, { ...row, params: { ...params, password: "another" } }), false);
  assert.equal(sameProxy(row, { ...row, udp: false }), false);
});

test("YAML 专属节点不降级为普通代理，未知字段默认遮盖", () => {
  for (const kind of ["ssr", "snell", "hysteria", "wireguard", "ssh", "mieru"] as const) {
    assert.equal(isYamlNodeKind(kind), true); assert.equal(NODE_KINDS.includes(kind), true);
  }
  for (const key of ["private-key", "psk", "auth-str", "unfamiliar-field"]) assert.equal(privateNodeParam(key), true);
});
