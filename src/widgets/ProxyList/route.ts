import type { ChainLink } from "../../entities/proxy";
import type { T } from "../../shared/i18n";

/// The names of a chain's stops, first hop first: a deleted hop reads as
/// "Deleted hop", so the route keeps its place in the order.
export function routeNames(links: ChainLink[], t: T): string[] {
  return links.map((l) => (l.missing ? t("proxyRoute.deletedHop") : l.proxy.name || `${l.proxy.host}:${l.proxy.port}`));
}
