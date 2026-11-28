import { JSON_SCHEMA, load } from "js-yaml";
import { isNodeKind, isYamlNodeKind } from "../../entities/proxy/lib/kinds.ts";
import type { ProxyEntry, ProxyKind } from "../../entities/proxy/model/types";

type MapValue = Record<string, unknown>;
const map = (v: unknown): v is MapValue => v !== null && typeof v === "object" && !Array.isArray(v);
const bad = (): never => { throw new Error("节点字段无效或超出开发预览支持范围"); };
const scalar = (v: unknown) => typeof v === "string" || typeof v === "number" || typeof v === "boolean" ? String(v) : bad();
const text = (v: unknown) => typeof v === "string" ? v : bad();

const paramNames: Record<string, string> = {
  uuid: "uuid", password: "password", cipher: "cipher", flow: "flow", network: "network", obfs: "obfs",
  servername: "sni", sni: "sni", alterId: "alter_id", "client-fingerprint": "fp", "obfs-password": "obfs_password",
  "congestion-controller": "congestion", ports: "ports", up: "up", down: "down", "skip-cert-verify": "skip_cert",
  "idle-session-check-interval": "idle_session_check_interval", "idle-session-timeout": "idle_session_timeout", "min-idle-session": "min_idle_session",
};
const common = new Set(["name", "server", "port", "type", "udp"]);

function entry(v: unknown): ProxyEntry {
  if (!map(v)) return bad();
  const raw = text(v.type).toLowerCase();
  const kind = (raw === "hy2" ? "hysteria2" : raw) as ProxyKind;
  const host = text(v.server);
  const port = Number(scalar(v.port));
  if (!host || /\s/.test(host) || !Number.isInteger(port) || port < 1 || port > 65535) return bad();
  const name = v.name == null ? host : text(v.name);
  const base = { id: "", kind, name, host, port, country: "", notes: "", username: "", password: "" };
  if (kind === "socks5" || kind === "http" || kind === "https") {
    if (Object.keys(v).some((k) => !["type", "port", "server", "name", "tls", "username", "password"].includes(k)) ||
        (v.tls != null && typeof v.tls !== "boolean") || (v.tls && kind === "socks5")) return bad();
    return { ...base, id: crypto.randomUUID(), kind: v.tls ? "https" : kind, username: text(v.username ?? ""), password: text(v.password ?? "") };
  }
  if (!isNodeKind(kind)) return bad();
  // 扩展节点由桌面内核验证，开发预览不把未经验证的配置标记为导入成功。
  if (isYamlNodeKind(kind)) throw new Error("此协议请在桌面版导入 YAML");
  if (v.udp != null && typeof v.udp !== "boolean") return bad();
  const params: Record<string, string> = {};
  for (const [k, value] of Object.entries(v)) {
    if (common.has(k)) continue;
    if (Object.prototype.hasOwnProperty.call(paramNames, k)) {
      if (k === "skip-cert-verify" && typeof value !== "boolean") return bad();
      params[paramNames[k]] = scalar(value);
    } else if (k === "alpn" && Array.isArray(value)) params.alpn = value.map(text).join(",");
    else if (k === "tls" && typeof value === "boolean") { if (value && !params.security) params.security = "tls"; }
    else if (k === "reality-opts" && map(value) && Object.keys(value).every((x) => ["public-key", "short-id"].includes(x))) {
      params.security = "reality"; params.pbk = text(value["public-key"]);
      if (value["short-id"] != null) params.sid = scalar(value["short-id"]);
    } else if (k === "grpc-opts" && map(value) && Object.keys(value).every((x) => x === "grpc-service-name")) params.grpc_service = text(value["grpc-service-name"]);
    else if (k === "ws-opts" && map(value) && Object.keys(value).every((x) => ["path", "headers"].includes(x))) {
      if (value.path != null) params.path = text(value.path);
      if (value.headers != null) {
        if (!map(value.headers) || Object.keys(value.headers).some((x) => x !== "Host")) return bad();
        params.ws_host = text(value.headers.Host);
      }
    } else return bad();
  }
  const required = kind === "ss" ? ["cipher", "password"] : kind === "tuic" ? ["uuid", "password"] : [kind === "vless" || kind === "vmess" ? "uuid" : "password"];
  if (required.some((k) => !params[k]) || (params.network && !["tcp", "ws", "grpc"].includes(params.network))) return bad();
  if (kind === "hysteria2" && params.ports && !params.ports.split(",").every((s) => {
    const m = /^(\d+)(?:-(\d+))?$/.exec(s);
    return m && +m[1] > 0 && +m[1] <= +(m[2] ?? m[1]) && +(m[2] ?? m[1]) <= 65535;
  })) return bad();
  return { ...base, params, udp: v.udp !== false, subscription: null };
}

export function parseClashYaml(input: string): ProxyEntry[] | null {
  const first = input.split(/\r?\n/).map((s) => s.trim()).find((s) => s && !s.startsWith("#")) ?? "";
  if (!/^(?:\{|\[(?![\da-f:.]+\]:\d)|-(?:\s|--$)|[\w-]+:(?:\s|$))/i.test(first)) return null;
  if (input.length > 2 * 1024 * 1024) throw new Error("粘贴内容过长");
  let root: unknown;
  try { root = load(input, { schema: JSON_SCHEMA }); } catch { throw new Error("节点 YAML 格式无效"); }
  const rows = map(root) && "proxies" in root ? root.proxies : Array.isArray(root) ? root : [root];
  if (!Array.isArray(rows) || !rows.length || rows.length > 10000) throw new Error("节点列表为空或过长");
  return rows.map((v, i) => {
    try { return entry(v); } catch (e) { throw new Error(`第 ${i + 1} 个节点：${e instanceof Error ? e.message : "节点无效"}`); }
  });
}
