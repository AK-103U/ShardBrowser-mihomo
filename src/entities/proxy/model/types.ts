/** The kinds the engine takes as `--proxy-server` itself. */
export type ClassicProxyKind = "socks5" | "http" | "https";
/** A Mihomo node's protocol, as Mihomo names its `type`. The launcher runs
 *  Mihomo and hands the engine a local SOCKS5 port in its place. */
export type ShareNodeKind = "vless" | "vmess" | "trojan" | "ss" | "hysteria2" | "tuic" | "anytls";
export type YamlNodeKind = "ssr" | "snell" | "hysteria" | "wireguard" | "ssh" | "mieru";
export type NodeKind = ShareNodeKind | YamlNodeKind;
/** A chain: other proxies in a set order, the first nearest this computer.
 *  It is bound to profiles like any proxy and runs through Mihomo. */
export type ProxyKind = ClassicProxyKind | NodeKind | "chain";

export type ProxyEntry = {
  id: string;
  name: string;
  kind: ProxyKind;
  host: string;
  port: number;
  username: string;
  password: string;
  country: string;
  notes: string;
  /** A node's protocol settings by Mihomo's names (uuid, password, sni,
   *  network, security, flow, pbk, sid, fp, path, ws_host, cipher, obfs,
   *  obfs_password, alter_id, congestion, alpn, plugin, up, down,
   *  skip_cert). Empty for SOCKS5 and HTTP. */
  params?: Record<string, string>;
  /** A node's imported Mihomo options that `params` has no name for (tfo,
   *  ech-opts, smux, extra headers…), kept as they came and merged under
   *  `params` into the config. Read-only: Save keeps the stored ones, and a
   *  change of kind drops them. */
  extra?: Record<string, unknown>;
  /** A chain's hops: proxy ids in order, the first nearest this computer,
   *  the last the exit websites see. Never a chain, never one id twice; at
   *  least 2, at most the Settings limit (3 by default). Only for kind "chain";
   *  a chain has no host, port or login of its own. */
  hops?: string[];
  /** The subscription this node came from: its server and settings follow
   *  each update; its name, upstream, country and notes are kept. */
  subscription?: string | null;
  /** Mihomo forwards UDP through this node (QUIC and WebRTC need it). On when absent. */
  udp?: boolean;
  /** A team's node: whether members' computers get its credentials. Off
   *  when absent: then only those who can edit it start profiles on it. */
  share_credentials?: boolean;
};

/** One hop of a chain test: how far the test got and how long it took to get there. */
export type ChainHop = {
  id: string;
  /** Round trip from this computer to this hop, through the hops before it. */
  ms: number | null;
  error: string | null;
};

/** A Clash/Mihomo subscription: a link that lists nodes, read again on a schedule. */
export type ProxySubscription = {
  id: string;
  name: string;
  url: string;
  /** Hours between updates; 0 updates only when asked. */
  interval_hours: number;
  /** The proxy the subscription is read through; null reads it directly. */
  via: string | null;
  /** New nodes in an update are added; off, an update only changes the ones there. */
  auto_add: boolean;
  /** "@<unix seconds>" of the last good update; null before the first. */
  updated_at: string | null;
  /** Why the last update failed; null when it worked. */
  error: string | null;
  /** From the `subscription-userinfo` header, bytes; null when the provider sends none. */
  used_bytes: number | null;
  total_bytes: number | null;
  /** "@<unix seconds>" the plan runs out; null when not given. */
  expires_at: string | null;
};

/** What reading a subscription found, before anything is added. */
export type SubscriptionPreview = {
  /** 跳过的节点序号与原因，不包含原始配置。 */
  skipped?: string[];
  /** The provider's name for it, from the response; "" when none. */
  name: string;
  used_bytes: number | null;
  total_bytes: number | null;
  expires_at: string | null;
  /** Every entry; `info` marks the ones providers put in to show traffic or
   *  expiry ("Traffic left: 151 GB"), which are not nodes. */
  entries: (ProxyEntry & { info?: boolean })[];
};

/** The Mihomo component on this computer and what it runs. */
export type MihomoStatus = {
  installed: boolean;
  version: string | null;
  /** The version the launcher would download (runtime.json). */
  latest: string;
  path: string | null;
  size_bytes: number;
  /** 0 to 100 while it downloads; null otherwise. */
  downloading: number | null;
  /** Running Mihomo processes and the local port each running profile goes out through. */
  processes: number;
  manual_running?: boolean;
  memory_mb: number;
  ports: { profile_id: string; port: number }[];
};

export type ProxyTestSnapshot = {
  first_seen: string;
  last_seen: string;
  ip: string;
  country_code: string;
  country: string;
  region: string;
  city: string;
  isp: string;
  timezone: string;
  latitude: number;
  longitude: number;
  tcp_ms: number | null;
  udp_ms: number | null;
  udp_error: string | null;
  /** Why this snapshot has no location. */
  geo_error: string | null;
  provider: string;
  /** A proxy run through Mihomo: each hop from this computer, first to
   *  last. A failed hop ends the list. Absent for a plain SOCKS5 or HTTP proxy. */
  hops?: ChainHop[];
};

export type BulkRowState = {
  entry: ProxyEntry;
  selected: boolean;
  status: "idle" | "testing" | "ok" | "fail";
  tcp_ms?: number | null;
  udp_ms?: number | null;
  country?: string;
  error?: string;
};
