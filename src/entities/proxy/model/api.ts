import { invoke } from "../../../shared/api/invoke";
import type { MihomoStatus, ProxyEntry, ProxySubscription, ProxyTestSnapshot, SubscriptionPreview } from "./types";

export const proxyList = () => invoke<ProxyEntry[]>("proxy_list");
export const proxySave = (entry: ProxyEntry) => invoke<ProxyEntry>("proxy_save", { entry });

/** A blank entry for the "new proxy" dialog. */
export const emptyProxy = (): ProxyEntry => ({
  id: "",
  name: "",
  kind: "socks5",
  host: "",
  port: 1080,
  username: "",
  password: "",
  country: "",
  notes: "",
});
export const proxyDelete = (id: string) => invoke("proxy_delete", { id });
export const proxyFullTest = (entry: ProxyEntry) => invoke<ProxyTestSnapshot>("proxy_full_test", { entry });
export const proxyLastTest = (id: string) => invoke<ProxyTestSnapshot | null>("proxy_last_test", { id });
export const proxyHistory = (id: string) => invoke<ProxyTestSnapshot[]>("proxy_history", { id });
export const proxyBulkParse = (text: string, kind: ProxyEntry["kind"]) => invoke<ProxyEntry[]>("proxy_bulk_parse", { text, kind });
export const proxyBulkSave = (entries: any[]) => invoke<number>("proxy_bulk_save", { entries });
export const proxyBulkImport = (text: string, kind: string) => invoke<number>("proxy_bulk_import", { text, kind });

/** #162: the proxies with a change-IP link; the link itself stays on this computer. */
export const proxyRotationIds = () => invoke<string[]>("proxy_rotation_ids");
export const proxyRotationGet = (id: string) => invoke<string | null>("proxy_rotation_get", { id });
export const proxyRotationSet = (id: string, url: string | null) => invoke<void>("proxy_rotation_set", { id, url });
export type ChangeIpResult = {
  before: string | null;
  after: { ip: string; country_code: string; city: string } | null;
  changed: boolean;
};
export const proxyChangeIp = (id: string) => invoke<ChangeIpResult>("proxy_change_ip", { id });

// ---- Mihomo nodes and subscriptions -------------------------------------------

export const proxySubList = () => invoke<ProxySubscription[]>("proxy_sub_list");
/** Reads `url` (through `via`, a proxy id, or directly) without adding anything. */
export const proxySubPreview = (url: string, via: string | null) => invoke<SubscriptionPreview>("proxy_sub_preview", { url, via });
/** Adds the subscription and the chosen entries of its preview; returns it as saved. */
export const proxySubAdd = (sub: ProxySubscription, entries: ProxyEntry[]) => invoke<ProxySubscription>("proxy_sub_add", { sub, entries });
export const proxySubSave = (sub: ProxySubscription) => invoke<ProxySubscription>("proxy_sub_save", { sub });
/** Reads it again now: `added`, `changed` and `removed` count its nodes. */
export const proxySubUpdate = (id: string) => invoke<{ added: number; changed: number; removed: number }>("proxy_sub_update", { id });
/** Deletes it and its nodes. */
export const proxySubDelete = (id: string) => invoke<void>("proxy_sub_delete", { id });

export const mihomoStatus = () => invoke<MihomoStatus>("mihomo_status");
/** Starts the download; `mihomoStatus().downloading` follows it. */
export const mihomoDownload = () => invoke<void>("mihomo_download");
export const mihomoRemove = () => invoke<void>("mihomo_remove");
export const mihomoStart = (id: string | null = null) => invoke<void>("mihomo_start", { id });
export const mihomoStop = () => invoke<void>("mihomo_stop");
export const mihomoRestart = () => invoke<void>("mihomo_restart");
/** The Mihomo config the launcher would write for `entry` and its chain, secrets shown or masked. */
export const mihomoConfigPreview = (entry: ProxyEntry, reveal: boolean) => invoke<string>("mihomo_config_preview", { entry, reveal });
/** The last lines Mihomo wrote. */
export const mihomoLog = () => invoke<string[]>("mihomo_log");
