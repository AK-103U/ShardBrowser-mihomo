// Mock of the Mihomo side of the backend: nodes (VLESS, Hysteria2 and the
// rest), chains of proxies, Clash/Mihomo subscriptions and the
// Mihomo component itself. Seed data and handlers, wired in handlers.ts.
import type { MockState } from "./fixtures";
import type { Ctx, Handler } from "./handlers";
import { newId, sleep } from "./store";
import type {
  ChainHop, MihomoStatus, ProxyEntry, ProxyKind, ProxySubscription, ProxyTestSnapshot, SubscriptionPreview,
} from "../../entities/proxy/model/types";
import { SHARE_KINDS } from "../../entities/proxy/lib/kinds";
import { chainOf, defaultParams, isChain, isNodeKind, proxiesById, viaMihomo } from "../../entities/proxy/lib/kinds";

export type MockMihomo = { installed: boolean; version: string | null; downloading: number | null };

const LATEST = "1.19.17";
const unixIn = (hours: number) => `@${Math.floor((Date.now() + hours * 3600_000) / 1000)}`;
const nowStamp = () => `@${Math.floor(Date.now() / 1000)}`;

// ---- seed --------------------------------------------------------------------------

export const NODE_SEED: ProxyEntry[] = [
  {
    id: "px-n-hk1", name: "HK 跳板 01", kind: "vless", host: "hk1.cloudnode.example", port: 443, username: "", password: "", country: "HK", notes: "",
    params: { uuid: "8d2f6c1e-3b7a-4f0e-9a51-2c6b0e7d4f19", flow: "xtls-rprx-vision", network: "tcp", security: "reality", sni: "www.microsoft.com", fp: "chrome", pbk: "Zk3pQ8yJ2bW0lV7nR4tX9cF1dH6sA5mE3uK8oL2iG0", sid: "6ba85179" },
    subscription: "sub-cloud", udp: true,
  },
  {
    id: "px-n-sg2", name: "SG Trojan 02", kind: "trojan", host: "sg2.cloudnode.example", port: 443, username: "", password: "", country: "SG", notes: "",
    params: { password: "tr0jan-sg2-9f81c", network: "tcp", sni: "sg2.cloudnode.example", fp: "chrome", skip_cert: "false" },
    subscription: "sub-cloud", udp: true, share_credentials: true,
  },
  {
    id: "px-n-jp3", name: "JP Hysteria2 03", kind: "hysteria2", host: "jp3.cloudnode.example", port: 8443, username: "", password: "", country: "JP", notes: "",
    params: { password: "hy2-jp3-71de0", sni: "jp3.cloudnode.example", obfs: "salamander", obfs_password: "cn-obfs-77", up: "50", down: "200" },
    subscription: "sub-cloud", udp: true, share_credentials: true,
  },
  {
    id: "px-n-us4", name: "US-West VLESS 04", kind: "vless", host: "us4.cloudnode.example", port: 443, username: "", password: "", country: "US", notes: "",
    params: { uuid: "1f0c9b2e-77aa-4c1d-8e3f-5a6b7c8d9e0f", flow: "", network: "ws", path: "/vl", ws_host: "us4.cloudnode.example", security: "tls", sni: "us4.cloudnode.example", fp: "chrome" },
    subscription: "sub-cloud", udp: true,
  },
  {
    id: "px-n-tw5", name: "TW SS 05", kind: "ss", host: "tw5.cloudnode.example", port: 20005, username: "", password: "", country: "TW", notes: "",
    params: { cipher: "2022-blake3-aes-128-gcm", password: "Q2xvdWRub2RlVFc1S2V5MTIzNA==", plugin: "" },
    subscription: "sub-cloud", udp: true,
  },
  {
    id: "px-n-kr6", name: "KR TUIC 06", kind: "tuic", host: "kr6.cloudnode.example", port: 443, username: "", password: "", country: "KR", notes: "",
    params: { uuid: "c7e2a1b0-1d2e-4f3a-9b8c-7d6e5f4a3b2c", password: "tuic-kr6-2b7", congestion: "bbr", alpn: "h3", sni: "kr6.cloudnode.example" },
    subscription: "sub-cloud", udp: true,
  },
  {
    id: "px-b-jp", name: "Backup JP VMess", kind: "vmess", host: "jp.backup.example.org", port: 443, username: "", password: "", country: "JP", notes: "",
    params: { uuid: "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d", alter_id: "0", cipher: "auto", network: "ws", path: "/vm", ws_host: "jp.backup.example.org", security: "tls", sni: "jp.backup.example.org" },
    subscription: "sub-backup", udp: true,
  },
  {
    id: "px-b-hk", name: "Backup HK SS", kind: "ss", host: "hk.backup.example.org", port: 8388, username: "", password: "", country: "HK", notes: "",
    params: { cipher: "aes-256-gcm", password: "YmFja3VwLWhrLXNz", plugin: "" },
    subscription: "sub-backup", udp: true,
  },
  {
    id: "px-vps-tyo", name: "自建 VPS Tokyo", kind: "vmess", host: "198.51.100.23", port: 443, username: "", password: "", country: "JP", notes: "Vultr, Tokyo.",
    params: { uuid: "5a1d7e3c-2b4f-4c6a-9d8e-1f0a2b3c4d5e", alter_id: "0", cipher: "auto", network: "ws", path: "/ray", ws_host: "vps.mydomain.example", security: "tls", sni: "vps.mydomain.example" },
    subscription: null, udp: true,
  },
  {
    id: "px-res-us", name: "US 住宅 LA", kind: "socks5", host: "res.example-isp.com", port: 7000, username: "user-zone-us-session-82jd", password: "Rp7-k2v9-Lx", country: "US", notes: "Residential, sticky 30 min",
    subscription: null,
  },
  {
    id: "px-res-uk", name: "UK 住宅 Manchester", kind: "socks5", host: "gate.resi.example", port: 9000, username: "cust-881-country-gb", password: "uK9-m4n-77", country: "GB", notes: "Residential gate, Manchester.",
    subscription: null,
  },
  // Chains: entries of their own, made of the proxies above in any order.
  {
    id: "px-chain-uk", name: "UK 住宅三跳", kind: "chain", host: "", port: 0, username: "", password: "", country: "", notes: "HK node, own VPS, then the residential gate.",
    hops: ["px-n-hk1", "px-vps-tyo", "px-res-uk"],
  },
  {
    id: "px-chain-us", name: "US 住宅经香港", kind: "chain", host: "", port: 0, username: "", password: "", country: "", notes: "",
    hops: ["px-n-hk1", "px-res-us"],
  },
];

export const SUB_SEED: ProxySubscription[] = [
  {
    id: "sub-cloud", name: "云端加速", url: "https://sub.cloudnode.example/api/v1/client/subscribe?token=8f2c41e09b7a4d",
    interval_hours: 12, via: null, auto_add: true, updated_at: unixIn(-2), error: null,
    used_bytes: Math.round(182.4 * 2 ** 30), total_bytes: 500 * 2 ** 30, expires_at: unixIn(24 * 93),
  },
  {
    id: "sub-backup", name: "备用订阅", url: "https://backup.example.org/clash/config.yaml?key=d41d8cd98f00b2",
    interval_hours: 24, via: "px-n-hk1", auto_add: false, updated_at: unixIn(-72),
    error: "the server answered 403 Forbidden: the link may have expired or been replaced",
    used_bytes: null, total_bytes: null, expires_at: null,
  },
];

export const mihomoSeed = (): MockMihomo => ({ installed: true, version: LATEST, downloading: null });

/** Round trip from this computer to each seeded proxy, through the hops before it, ms. */
const LATENCY: Record<string, number> = {
  "px-n-hk1": 38, "px-n-sg2": 71, "px-n-jp3": 54, "px-n-us4": 162, "px-n-tw5": 88, "px-n-kr6": 61,
  "px-vps-tyo": 61, "px-res-us": 176, "px-res-uk": 229,
};
/** Why a seeded node fails its test. */
const DEAD: Record<string, string> = {
  "px-b-jp": "handshake failed: the server refused this UUID",
  "px-b-hk": "connect timed out after 10000 ms",
};
const GEO: Record<string, [string, string, string, string, string, string]> = {
  HK: ["Hong Kong", "Hong Kong", "Hong Kong", "Cloudnode Ltd", "Asia/Hong_Kong", "103.152.220.14"],
  SG: ["Singapore", "Singapore", "Singapore", "Cloudnode SG", "Asia/Singapore", "43.156.88.21"],
  JP: ["Japan", "Tokyo", "Tokyo", "Vultr Holdings", "Asia/Tokyo", "45.76.201.9"],
  US: ["United States", "California", "Los Angeles", "Charter Communications", "America/Los_Angeles", "72.14.201.88"],
  TW: ["Taiwan", "Taipei", "Taipei", "Chunghwa Telecom", "Asia/Taipei", "61.216.3.140"],
  KR: ["South Korea", "Seoul", "Seoul", "KT Corporation", "Asia/Seoul", "121.134.77.5"],
  GB: ["United Kingdom", "England", "Manchester", "Virgin Media", "Europe/London", "81.2.69.160"],
  DE: ["Germany", "Berlin", "Berlin", "Deutsche Telekom AG", "Europe/Berlin", "91.64.120.33"],
};

function latencyOf(p: ProxyEntry): number {
  if (LATENCY[p.id] != null) return LATENCY[p.id];
  let h = 0;
  for (const ch of p.host) h = (h * 31 + ch.charCodeAt(0)) % 997;
  return 40 + (h % 160);
}

/** A test of `p` as the backend runs it through Mihomo: hop by hop, the exit's geo at the end. */
function chainSnapshot(p: ProxyEntry, proxies: ProxyEntry[], previous?: ProxyTestSnapshot, at?: string): ProxyTestSnapshot {
  const links = chainOf(p, proxiesById(proxies));
  const hops: ChainHop[] = [];
  let failed: string | null = null;
  let prev = 0;
  for (const link of links) {
    if (link.missing) { failed = `hop ${link.id} no longer exists`; hops.push({ id: link.id, ms: null, error: failed }); break; }
    const hop = link.proxy;
    const dead = DEAD[hop.id] ?? (hop.name.toLowerCase().includes("expired") ? "connect timed out after 8000 ms" : null);
    if (dead) { failed = dead; hops.push({ id: hop.id, ms: null, error: dead }); break; }
    // Each hop adds its leg to the round trip so far: the first is its own,
    // the next ones less, since part of the way is already covered.
    const ms = hops.length === 0 ? latencyOf(hop) : prev + Math.round(latencyOf(hop) * 0.6);
    hops.push({ id: hop.id, ms, error: null });
    prev = ms;
  }
  // Websites see the exit: a chain's last hop.
  const exit = links[links.length - 1]?.proxy ?? p;
  const g = GEO[exit.country] ?? GEO.US;
  const ok = !failed;
  const last = hops[hops.length - 1];
  return {
    first_seen: previous?.first_seen ?? at ?? nowStamp(),
    last_seen: at ?? nowStamp(),
    ip: ok ? (exit.subscription || isNodeKind(exit.kind) ? g[5] : previous?.ip || g[5]) : "",
    country_code: ok ? exit.country : "",
    country: ok ? g[0] : "",
    region: ok ? g[1] : "",
    city: ok ? g[2] : "",
    isp: ok ? g[3] : "",
    timezone: ok ? g[4] : "",
    latitude: 0,
    longitude: 0,
    tcp_ms: ok ? last.ms : null,
    // Mihomo relays UDP for the protocols that carry it; a SOCKS5 hop's own relay decides the rest.
    udp_ms: ok && p.udp !== false ? (last.ms ?? 0) + 6 : null,
    udp_error: ok && p.udp === false ? "UDP is off for this node" : null,
    geo_error: ok ? null : failed,
    provider: "ip-api.com",
    // Only a route through Mihomo has hops to show.
    ...(viaMihomo(p) ? { hops } : {}),
  };
}

/** Seed history for the nodes and chains, as the fixtures' `snapshot` does for the rest. */
export function nodeSnapshots(proxies: ProxyEntry[]): Record<string, ProxyTestSnapshot[]> {
  const out: Record<string, ProxyTestSnapshot[]> = {};
  const ago = (min: number) => `@${Math.floor((Date.now() - min * 60_000) / 1000)}`;
  for (const p of proxies) {
    // The plain proxies among the seed (the residential gates) get history too.
    if (p.id === "px-n-tw5") continue;
    out[p.id] = [chainSnapshot(p, proxies, undefined, ago(3 * 24 * 60)), chainSnapshot(p, proxies, undefined, ago(26 * 60)), chainSnapshot(p, proxies, undefined, ago(14))];
  }
  return out;
}

// ---- parsing -----------------------------------------------------------------------

const COUNTRY_WORDS: [string, RegExp][] = [
  ["HK", /\bHK\b|香港|hong ?kong/i], ["JP", /\bJP\b|日本|tokyo|osaka/i], ["SG", /\bSG\b|新加坡|singapore/i],
  ["TW", /\bTW\b|台湾|taiwan/i], ["US", /\bUS\b|美国|united states|los angeles/i], ["DE", /\bDE\b|德国|germany|berlin/i],
  ["GB", /\bGB\b|\bUK\b|英国|united kingdom|london/i], ["KR", /\bKR\b|韩国|korea|seoul/i],
];
export const guessCountry = (name: string) => COUNTRY_WORDS.find(([, re]) => re.test(name))?.[0] ?? "";

function b64(s: string): string {
  let t = s.replace(/-/g, "+").replace(/_/g, "/");
  while (t.length % 4) t += "=";
  const bin = atob(t);
  return new TextDecoder().decode(Uint8Array.from(bin, (c) => c.charCodeAt(0)));
}
const dec = (s: string) => { try { return decodeURIComponent(s); } catch { return s; } };

/** v2rayN 式订阅：整段 Base64（可折行）解出链接列表；不是这种格式时原样返回。 */
export function unwrapBase64(text: string): string {
  if (text.includes("://")) return text;
  const compact = text.replace(/\s+/g, "");
  if (!compact || !/^[A-Za-z0-9+/_-]+=*$/.test(compact)) return text;
  try {
    const out = b64(compact.replace(/=+$/, ""));
    return out.includes("://") ? out.replace(/^﻿/, "") : text;
  } catch { return text; }
}

function node(kind: ProxyKind, name: string, host: string, port: number, params: Record<string, string>): ProxyEntry {
  return {
    id: `px-${newId().slice(0, 6)}`, name: name || `${host}:${port}`, kind, host, port, username: "", password: "",
    country: guessCountry(name), notes: "", params: { ...defaultParams(kind), ...params }, subscription: null, udp: true,
  };
}

/** One share link (vless://, vmess://, trojan://, ss://, hysteria2:// or hy2://, tuic://), or null. */
export function parseShareLine(line: string): ProxyEntry | null {
  const m = /^([\w+-]+):\/\/(.+)$/i.exec(line.trim());
  if (!m) return null;
  const scheme = m[1].toLowerCase();
  const kind = SHARE_KINDS.find((k) => k === (scheme === "hy2" ? "hysteria2" : scheme));
  if (!kind) return null;
  let rest = m[2];
  let name = "";
  const hash = rest.indexOf("#");
  if (hash >= 0) { name = dec(rest.slice(hash + 1)); rest = rest.slice(0, hash); }
  try {
    if (kind === "vmess" && !rest.includes("@")) {
      const j = JSON.parse(b64(rest)) as Record<string, string | number>;
      return node("vmess", String(j.ps ?? name), String(j.add), Number(j.port), {
        uuid: String(j.id ?? ""), alter_id: String(j.aid ?? "0"), cipher: String(j.scy ?? "auto"), network: String(j.net ?? "tcp"),
        path: String(j.path ?? ""), ws_host: String(j.host ?? ""), security: j.tls ? "tls" : "none", sni: String(j.sni ?? ""),
      });
    }
    const q = rest.indexOf("?");
    const query = new URLSearchParams(q >= 0 ? rest.slice(q + 1).replace(/\+/g, "%2B") : "");
    if (q >= 0) rest = rest.slice(0, q);
    rest = rest.replace(/\/$/, "");
    let user = "";
    let hp = rest;
    const at = rest.lastIndexOf("@");
    if (at >= 0) { user = dec(rest.slice(0, at)); hp = rest.slice(at + 1); }
    if (kind === "ss" && at < 0) {
      const all = b64(hp);
      const a = all.lastIndexOf("@");
      user = all.slice(0, a);
      hp = all.slice(a + 1);
    }
    const ep = /^(\[[\da-f:.]+\]|[^:/?#@\s]+)(?::([\d,-]+))?$/i.exec(hp);
    if (!ep || !user || (!ep[2] && kind !== "hysteria2")) return null;
    const host = ep[1].replace(/^\[|\]$/g, "");
    const ports = ep[2] && /[,-]/.test(ep[2]) ? ep[2] : "";
    const port = Number((ep[2] ?? "443").split(/[,-]/)[0]);
    if (!port || port > 65535 || (ports && kind !== "hysteria2")) return null;
    const g = (k: string) => query.get(k) ?? "";
    switch (kind) {
      case "vless":
        return node(kind, name, host, port, {
          uuid: user, flow: g("flow"), network: g("type") || "tcp", security: g("security") || "none", sni: g("sni"),
          fp: g("fp") || "chrome", pbk: g("pbk"), sid: g("sid"), path: g("path"), ws_host: g("host"),
        });
      case "trojan":
        return node(kind, name, host, port, { password: user, network: g("type") || "tcp", sni: g("sni") || host, fp: g("fp") || "chrome", path: g("path"), skip_cert: g("allowInsecure") === "1" ? "true" : "false" });
      case "hysteria2": case "anytls": {
        const p: Record<string, string> = { password: kind === "anytls" && rest.slice(0, at).includes(":") ? decodeURIComponent(rest.slice(rest.indexOf(":") + 1, at)) : user };
        if (ports) p.ports = ports;
        const fields: Record<string, string> = kind === "hysteria2"
          ? { ports: "ports", mport: "ports", up: "up", down: "down", obfs: "obfs", "obfs-password": "obfs_password" }
          : { "idle-session-check-interval": "idle_session_check_interval", "idle-session-timeout": "idle_session_timeout", "min-idle-session": "min_idle_session" };
        for (const [k, value] of query) {
          if (["insecure", "skip-cert-verify", "allowInsecure"].includes(k)) {
            if (p.skip_cert !== undefined || !/^(true|false|1|0)$/i.test(value)) return null;
            p.skip_cert = String(/^(true|1)$/i.test(value)); continue;
          }
          const key = ["sni", "alpn", "fp"].includes(k) ? k : Object.prototype.hasOwnProperty.call(fields, k) ? fields[k] : null;
          if (!key || p[key] !== undefined) return null;
          if (kind === "anytls" && key.includes("session") && (!/^\d+$/.test(value) || +value > 4294967295)) return null;
          p[key] = value;
        }
        if (!p.password || (p.ports && !p.ports.split(",").every((v) => {
          const m = /^(\d+)(?:-(\d+))?$/.exec(v);
          return m && +m[1] > 0 && +m[1] <= +(m[2] ?? m[1]) && +(m[2] ?? m[1]) <= 65535;
        }))) return null;
        return { ...node(kind, name, host, port, p), id: "" };
      }
      case "tuic": {
        const [uuid, password = ""] = user.split(":");
        return node(kind, name, host, port, { uuid, password, sni: g("sni"), congestion: g("congestion_control") || "bbr", alpn: g("alpn") || "h3" });
      }
      case "ss": {
        const plain = user.includes(":") ? user : b64(user);
        const i = plain.indexOf(":");
        return node(kind, name, host, port, { cipher: plain.slice(0, i), password: plain.slice(i + 1), plugin: g("plugin").split(";")[0] });
      }
      default:
        return node(kind, name, host, port, { uuid: user });
    }
  } catch {
    return null;
  }
}

// ---- config preview ----------------------------------------------------------------

const yq = (s: string) => (/^[\w./-]+$/.test(s) ? s : JSON.stringify(s));

function yamlOf(p: ProxyEntry, reveal: boolean, name = `px-${p.id.replace(/^px-/, "")}`, dialer?: string): string[] {
  const hide = (v: string | undefined) => (reveal ? yq(v ?? "") : "\"••••••\"");
  const P = p.params ?? {};
  const L = [`  - name: ${name}    # ${p.name}`, `    type: ${p.kind === "https" ? "http" : p.kind}`, `    server: ${yq(p.host)}`, `    port: ${p.port}`];
  const tls = () => { if (P.security && P.security !== "none") L.push("    tls: true", `    servername: ${yq(P.sni ?? "")}`); };
  const net = () => {
    if (P.network && P.network !== "tcp") L.push(`    network: ${P.network}`);
    if (P.network === "ws") L.push("    ws-opts:", `      path: ${yq(P.path || "/")}`, ...(P.ws_host ? ["      headers:", `        Host: ${yq(P.ws_host)}`] : []));
  };
  switch (p.kind) {
    case "socks5": case "http": case "https":
      if (p.username) L.push(`    username: ${yq(p.username)}`, `    password: ${hide(p.password)}`);
      if (p.kind === "https") L.push("    tls: true");
      break;
    case "vless":
      L.push(`    uuid: ${hide(P.uuid)}`);
      if (P.flow) L.push(`    flow: ${P.flow}`);
      net(); tls();
      if (P.fp) L.push(`    client-fingerprint: ${P.fp}`);
      if (P.security === "reality") L.push("    reality-opts:", `      public-key: ${yq(P.pbk ?? "")}`, `      short-id: ${yq(P.sid ?? "")}`);
      break;
    case "vmess":
      L.push(`    uuid: ${hide(P.uuid)}`, `    alterId: ${P.alter_id || 0}`, `    cipher: ${P.cipher || "auto"}`);
      net(); tls();
      break;
    case "trojan":
      L.push(`    password: ${hide(P.password)}`, `    sni: ${yq(P.sni ?? "")}`);
      if (P.fp) L.push(`    client-fingerprint: ${P.fp}`);
      if (P.skip_cert === "true") L.push("    skip-cert-verify: true");
      net();
      break;
    case "ss":
      L.push(`    cipher: ${P.cipher}`, `    password: ${hide(P.password)}`);
      if (P.plugin) L.push(`    plugin: ${P.plugin}`);
      break;
    case "hysteria2":
      if (P.obfs) L.push(`    obfs: ${P.obfs}`, `    obfs-password: ${hide(P.obfs_password)}`);
      for (const key of ["ports", "up", "down"]) if (P[key]) L.push(`    ${key}: ${JSON.stringify(P[key])}`);
      break;
    case "anytls":
      for (const k of ["idle_session_check_interval", "idle_session_timeout", "min_idle_session"]) {
        if (P[k]) L.push(`    ${k.replace(/_/g, "-")}: ${P[k]}`);
      }
      break;
    case "tuic":
      L.push(`    uuid: ${hide(P.uuid)}`, `    password: ${hide(P.password)}`, `    congestion-controller: ${P.congestion || "bbr"}`, `    alpn: [${P.alpn || "h3"}]`, `    sni: ${yq(P.sni ?? "")}`);
      break;
  }
  if (p.kind === "hysteria2" || p.kind === "anytls") {
    L.push(`    password: ${hide(P.password)}`);
    if (P.sni) L.push(`    sni: ${yq(P.sni)}`);
    if (P.fp) L.push(`    client-fingerprint: ${yq(P.fp)}`);
    if (P.alpn) L.push(`    alpn: ${JSON.stringify(P.alpn.split(","))}`);
    if (P.skip_cert) L.push(`    skip-cert-verify: ${P.skip_cert === "true"}`);
  }
  if (isNodeKind(p.kind)) L.push(`    udp: ${p.udp !== false}`);
  // 导入时保留的其他选项：值未必公开，预览只在显示密钥时给出原值。
  for (const [k, v] of Object.entries(p.extra ?? {})) L.push(`    ${k}: ${reveal ? JSON.stringify(v) : "\"••••••\""}`);
  if (dialer) L.push(`    dialer-proxy: ${dialer}`);
  return L;
}

// ---- handlers ----------------------------------------------------------------------

function subsOf(state: MockState): ProxySubscription[] {
  return (state.subscriptions ??= SUB_SEED.map((s) => ({ ...s })));
}
function mihomoOf(state: MockState): MockMihomo {
  return (state.mihomo ??= mihomoSeed());
}

/** Running profiles that go out through Mihomo, each with its own local port. */
function ports(state: MockState): { profile_id: string; port: number }[] {
  const byId = proxiesById(state.proxies);
  const out: { profile_id: string; port: number }[] = [];
  let port = 47301;
  for (const id of state.order) {
    if (!state.running[id]) continue;
    const proxy = byId.get(state.profiles[id]?._meta.proxy_id ?? "");
    if (proxy && viaMihomo(proxy)) out.push({ profile_id: id, port: port++ });
  }
  return out;
}

const PREVIEW: SubscriptionPreview = {
  name: "星际网络", used_bytes: Math.round(48.2 * 2 ** 30), total_bytes: 200 * 2 ** 30, expires_at: unixIn(24 * 48),
  entries: [
    { ...node("ss", "剩余流量：151.8 GB", "127.0.0.1", 1, {}), info: true },
    { ...node("ss", "套餐到期：2027-01-15", "127.0.0.1", 2, {}), info: true },
    node("vless", "香港 01 IPLC", "hk01.starnet.example", 443, { uuid: "2c1f…", security: "reality", sni: "www.apple.com" }),
    node("trojan", "香港 02", "hk02.starnet.example", 443, { password: "st-hk02", sni: "hk02.starnet.example" }),
    node("hysteria2", "日本 01", "jp01.starnet.example", 8443, { password: "st-jp01", sni: "jp01.starnet.example" }),
    node("vless", "日本 02", "jp02.starnet.example", 443, { uuid: "9e8d…", security: "tls", network: "ws", sni: "jp02.starnet.example" }),
    node("ss", "新加坡 01", "sg01.starnet.example", 30001, { cipher: "2022-blake3-aes-128-gcm", password: "c3Rhcm5ldA==" }),
    node("vmess", "美国 01", "us01.starnet.example", 443, { uuid: "77aa…", network: "ws", security: "tls" }),
    node("tuic", "台湾 01", "tw01.starnet.example", 443, { uuid: "3b4c…", password: "st-tw01" }),
  ],
};

export const mihomoHandlers: Record<string, Handler> = {
  proxy_sub_list: (_a, { state }) => subsOf(state),
  proxy_sub_preview: async ({ url, via }, { state }) => {
    await sleep(900);
    const u = String(url ?? "").trim();
    if (!/^https?:\/\/\S+$/i.test(u)) throw "the link must start with http:// or https://";
    if (/403|expired/i.test(u)) throw "the server answered 403 Forbidden: the link may have expired or been replaced";
    if (via && !state.proxies.some((p) => p.id === via)) throw `the proxy ${String(via)} it is read through no longer exists`;
    // Fresh ids each time: a preview is never saved as it is.
    return { ...PREVIEW, entries: PREVIEW.entries.map((e) => ({ ...e, id: `px-${newId().slice(0, 6)}` })) };
  },
  proxy_sub_add: ({ sub, entries }, ctx) => {
    const s = { ...(sub as ProxySubscription), id: `sub-${newId().slice(0, 6)}`, updated_at: nowStamp(), error: null };
    subsOf(ctx.state).push(s);
    for (const e of entries as ProxyEntry[]) ctx.state.proxies.push({ ...e, subscription: s.id });
    ctx.save();
    return s;
  },
  proxy_sub_save: ({ sub }, ctx) => {
    const list = subsOf(ctx.state);
    const s = sub as ProxySubscription;
    const i = list.findIndex((x) => x.id === s.id);
    if (i < 0) throw `no subscription ${s.id}`;
    list[i] = { ...list[i], ...s };
    ctx.save();
    return list[i];
  },
  proxy_sub_update: async ({ id }, ctx) => {
    await sleep(1100);
    const s = subsOf(ctx.state).find((x) => x.id === id);
    if (!s) throw `no subscription ${String(id)}`;
    if (/403|expired|backup/i.test(s.url)) {
      s.error = "the server answered 403 Forbidden: the link may have expired or been replaced";
      ctx.save();
      throw s.error;
    }
    s.updated_at = nowStamp();
    s.error = null;
    ctx.save();
    return { added: 0, changed: 0, removed: 0 };
  },
  proxy_sub_delete: ({ id }, ctx) => {
    ctx.state.subscriptions = subsOf(ctx.state).filter((s) => s.id !== id);
    const gone = new Set(ctx.state.proxies.filter((p) => p.subscription === id).map((p) => p.id));
    ctx.state.proxies = ctx.state.proxies.filter((p) => !gone.has(p.id));
    for (const g of gone) delete ctx.state.snapshots[g];
    ctx.save();
    return null;
  },

  mihomo_status: (_a, { state }): MihomoStatus => {
    const m = mihomoOf(state);
    const p = m.installed ? ports(state) : [];
    const perProfile = state.settings.mihomo_process_mode === "per_profile";
    const processes = p.length === 0 ? 0 : perProfile ? p.length : 1;
    return {
      installed: m.installed, version: m.version, latest: LATEST,
      path: m.installed ? "C:\\Users\\you\\AppData\\Local\\ShardBrowser\\components\\mihomo\\mihomo.exe" : null,
      size_bytes: m.installed ? 31_457_280 : 12_582_912, downloading: m.downloading,
      processes, memory_mb: processes === 0 ? 0 : perProfile ? 27 * processes : 22 + 6 * p.length, ports: p,
    };
  },
  mihomo_download: (_a, ctx) => {
    const m = mihomoOf(ctx.state);
    if (m.installed || m.downloading != null) return null;
    m.downloading = 0;
    const timer = setInterval(() => {
      m.downloading = Math.min(100, (m.downloading ?? 0) + 6 + Math.round(Math.random() * 6));
      if (m.downloading >= 100) {
        clearInterval(timer);
        m.downloading = null;
        m.installed = true;
        m.version = LATEST;
        ctx.save();
      }
    }, 150);
    return null;
  },
  mihomo_remove: (_a, ctx) => {
    const n = ports(ctx.state).length;
    if (n > 0) throw `Mihomo is in use by ${n} running profiles: stop them first`;
    const m = mihomoOf(ctx.state);
    m.installed = false;
    m.version = null;
    ctx.save();
    return null;
  },
  mihomo_restart: async () => { await sleep(700); return null; },
  mihomo_config_preview: ({ entry, reveal }, { state }) => {
    const e = entry as ProxyEntry;
    const byId = proxiesById(state.proxies);
    const lines = ["# Written by the launcher on each start; read-only.", "proxies:"];
    let out = `px-${e.id.replace(/^px-/, "") || "new"}`;
    if (isChain(e)) {
      // Each chain gets its own copy of every hop, each dialing through the
      // copy before it: one node may sit in several chains, at any place.
      const tag = (e.id || "new").replace(/^px-/, "");
      let before: string | undefined;
      (e.hops ?? []).forEach((id, i) => {
        const hop = byId.get(id);
        if (!hop) { lines.push(`  # hop ${i + 1}: ${id} no longer exists`); return; }
        const name = `${tag}-${i + 1}`;
        lines.push(...yamlOf(hop, !!reveal, name, before));
        before = name;
      });
      out = before ?? out;
    } else {
      lines.push(...yamlOf(e, !!reveal));
    }
    lines.push("", "listeners:", "  - name: profile-<id>", "    type: socks", "    listen: 127.0.0.1", "    port: 47301", `    proxy: ${out}`, "", "dns:", "  enable: false    # names resolve at the exit node");
    return lines.join("\n");
  },
  mihomo_log: (_a, { state }) => {
    const p = ports(state);
    const t = new Date();
    const hh = (m: number) => new Date(t.getTime() - m * 60_000).toTimeString().slice(0, 8);
    return [
      `${hh(42)} INF Mihomo ${mihomoOf(state).version ?? LATEST} started`,
      ...p.map((x) => `${hh(42)} INF SOCKS proxy listening at: 127.0.0.1:${x.port}`),
      `${hh(31)} INF [TCP] 127.0.0.1:52144 --> www.tiktok.com:443 using chain-uk-3[chain-uk-2]`,
      `${hh(31)} INF [UDP] 127.0.0.1:61022 --> stun.l.google.com:19302 using chain-uk-3[chain-uk-2]`,
      `${hh(12)} WRN [TCP] dial px-b-jp (jp.backup.example.org:443): handshake failed: the server refused this UUID`,
      `${hh(2)} INF [TCP] 127.0.0.1:53310 --> api.ipify.org:443 using px-n-jp3`,
    ];
  },
};

/** A test of a proxy that runs through Mihomo. Throws as the backend does when Mihomo is not installed. */
export async function testViaMihomo(e: ProxyEntry, ctx: Ctx): Promise<ProxyTestSnapshot> {
  if (!mihomoOf(ctx.state).installed) throw "Mihomo is not installed: download it in Settings, Mihomo";
  const testMs = (window as { __shardxMockTestMs?: number }).__shardxMockTestMs;
  await sleep(testMs ?? 700 + Math.random() * 900);
  const all = [...ctx.state.proxies.filter((p) => p.id !== e.id), e];
  const hist = ctx.state.snapshots[e.id] ?? [];
  const snap = chainSnapshot(e, all, hist[hist.length - 1]);
  if (e.id) { ctx.state.snapshots[e.id] = [...hist, snap].slice(-20); ctx.save(); }
  if (snap.geo_error) throw snap.geo_error;
  return snap;
}
