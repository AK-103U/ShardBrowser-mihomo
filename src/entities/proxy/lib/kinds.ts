import type { ClassicProxyKind, NodeKind, ProxyEntry, ProxyKind, ShareNodeKind, YamlNodeKind } from "../model/types";

export const CLASSIC_KINDS: readonly ClassicProxyKind[] = ["socks5", "http", "https"];
const SHARE_NAMES = { vless: "VLESS", vmess: "VMess", trojan: "Trojan", ss: "SS", hysteria2: "Hysteria2", tuic: "TUIC", anytls: "AnyTLS" } satisfies Record<ShareNodeKind, string>;
const YAML_NAMES = { ssr: "SSR", snell: "Snell", hysteria: "Hysteria", wireguard: "WireGuard", ssh: "SSH", mieru: "Mieru" } satisfies Record<YamlNodeKind, string>;
export const SHARE_KINDS = Object.keys(SHARE_NAMES) as ShareNodeKind[];
export const NODE_KINDS: readonly NodeKind[] = [...SHARE_KINDS, ...(Object.keys(YAML_NAMES) as YamlNodeKind[])];
export const isYamlNodeKind = (kind: string): kind is YamlNodeKind => Object.prototype.hasOwnProperty.call(YAML_NAMES, kind);

// 未知字段按敏感处理，不能靠猜测密码或密钥的命名规则来脱敏。
const PUBLIC_PARAMS = new Set(["version", "cipher", "protocol", "obfs", "mtu", "ip", "ipv6", "up", "down", "ports", "sni", "alpn", "network", "transport", "skip-cert-verify", "udp", "port-hopping"]);
export const privateNodeParam = (key: string): boolean => !PUBLIC_PARAMS.has(key);

/** A Mihomo node's protocol, not one the engine takes itself. */
export const isNodeKind = (kind: ProxyKind): kind is NodeKind => (NODE_KINDS as readonly string[]).includes(kind);

/** A chain of other proxies (`hops`), not a proxy with an address of its own. */
export const isChain = (p: Pick<ProxyEntry, "kind">): boolean => p.kind === "chain";

/// The word a protocol pill and the Type column show: short, as written by
/// the protocol's own docs (VMess, not VMESS). Not translated; a chain's word
/// is, so ProtocolPill says it through t().
const SHORT: Record<ProxyKind, string> = {
  socks5: "SOCKS5", http: "HTTP", https: "HTTPS",
  ...SHARE_NAMES, ...YAML_NAMES, chain: "Chain",
};
export const kindShort = (kind: ProxyKind): string => SHORT[kind] ?? kind.toUpperCase();

/// The protocol's full name, for a select or Peek's Type row.
const NAME: Record<ProxyKind, string> = { ...SHORT, ss: "Shadowsocks" };
export const kindName = (kind: ProxyKind): string => NAME[kind] ?? kind.toUpperCase();

/// The proxy runs through Mihomo: a node, or a chain.
export const viaMihomo = (p: Pick<ProxyEntry, "kind">): boolean => isNodeKind(p.kind) || isChain(p);

/** One stop of a route: a proxy, or the place a hop was that no longer exists. */
export type ChainLink = { proxy: ProxyEntry; missing?: false } | { proxy?: undefined; missing: true; id: string };

type ById = ReadonlyMap<string, ProxyEntry> | Record<string, ProxyEntry>;
const getter = (byId: ById) => (id: string) => (byId instanceof Map ? byId.get(id) : (byId as Record<string, ProxyEntry>)[id]);

/// The route from this computer for `p`, first hop first: a chain's hops in
/// order (a hop whose proxy was deleted is a `missing` link), or `p` alone.
export function chainOf(p: ProxyEntry, byId: ById): ChainLink[] {
  if (!isChain(p)) return [{ proxy: p }];
  const get = getter(byId);
  return (p.hops ?? []).map((id): ChainLink => {
    const hop = get(id);
    return hop ? { proxy: hop } : { missing: true, id };
  });
}

/// The exit of `p`: the proxy websites see. A chain's last hop (undefined
/// when it is deleted); a proxy itself otherwise.
export function exitOf(p: ProxyEntry, byId: ById): ProxyEntry | undefined {
  const links = chainOf(p, byId);
  return links[links.length - 1]?.proxy;
}

/// The chains that have `id` among their hops.
export const chainsUsing = (id: string, proxies: readonly ProxyEntry[]): ProxyEntry[] =>
  proxies.filter((p) => isChain(p) && (p.hops ?? []).includes(id));

/// What may be a hop: any proxy but a chain.
export const canBeHop = (p: ProxyEntry): boolean => !isChain(p);

/// Why these hops can’t be saved as a chain, or null when they can. `max` is
/// the Settings limit; `before` the hops the chain had when it was opened, so
/// a chain already over a lowered limit may still lose hops.
export function chainProblem(hops: readonly string[], byId: ById, max: number, before: readonly string[] = []):
  null | "tooFew" | "tooMany" | "duplicate" | "missing" | "nested" {
  const get = getter(byId);
  if (hops.length < 2) return "tooFew";
  if (hops.length > max && hops.length > before.length) return "tooMany";
  if (new Set(hops).size !== hops.length) return "duplicate";
  for (const id of hops) {
    const hop = get(id);
    if (!hop) return "missing";
    if (isChain(hop)) return "nested";
  }
  return null;
}

/// A Map by id, for `chainOf` and the rest.
export const proxiesById = (proxies: readonly ProxyEntry[]): Map<string, ProxyEntry> => new Map(proxies.map((p) => [p.id, p]));

/// The settings a new node of `kind` starts with (Edit's kind change, a blank node).
export function defaultParams(kind: ProxyKind): Record<string, string> {
  switch (kind) {
    case "vless": return { uuid: "", flow: "", network: "tcp", security: "reality", sni: "", fp: "chrome", pbk: "", sid: "" };
    case "vmess": return { uuid: "", alter_id: "0", cipher: "auto", network: "ws", path: "/", ws_host: "", security: "tls", sni: "" };
    case "trojan": return { password: "", network: "tcp", sni: "", fp: "chrome", skip_cert: "false" };
    case "ss": return { cipher: "2022-blake3-aes-128-gcm", password: "", plugin: "" };
    case "hysteria2": case "anytls": return {};
    case "tuic": return { uuid: "", password: "", congestion: "bbr", alpn: "h3", sni: "" };
    default: return {};
  }
}
