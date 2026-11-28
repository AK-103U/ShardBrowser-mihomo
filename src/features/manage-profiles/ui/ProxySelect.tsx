import { useEffect, useMemo } from "react";
import { type ComboboxOption } from "@proxyshard/shardx-ui-kit";
import { chainOf, duplicateLabels, exitOf, isChain, kindShort, proxiesById, proxyAddressHint, proxyLabel, useSubscriptions, type ProxyEntry } from "../../../entities/proxy";
import { bindRefusal, useAccess, useInTeam } from "../../../entities/space";
import { useT } from "../../../shared/i18n";
import { ProxyFlag } from "../../../shared/ui/ProxyFlag";

/// The proxy choices every picker shows (TYPE-07): "No proxy" first, then
/// each proxy by its name with host:port kept whole as the hint, its flag (a
/// globe in the same slot when it has none, so the names line up), and its
/// host, country and type as words the search finds. A name more than one
/// proxy has gets `host:port, CC` as the hint so they can be told apart
/// (owner item 11). A chain says its hops and exit in its hint, its flag is
/// the exit's, and its hops' names are words the search finds; a node of a
/// subscription names the subscription in its hint. Built once per
/// list, not per render (PERF-15: 1,000 proxies); `t` changes only with the
/// language, which rebuilds the tree. A bound proxy that is gone (`value`
/// names no proxy) reads as missing, never as No proxy (IFACE-01).
export function useProxyOptions(proxies: ProxyEntry[], value?: string | null): ComboboxOption[] {
  const t = useT();
  // A team binds only a proxy this member may use; one they cannot see comes with its profile.
  const team = useInTeam();
  const read = useAccess((s) => s.read);
  const subs = useSubscriptions((s) => s.subs);
  const subsStatus = useSubscriptions((s) => s.status);
  // The hints name a node's subscription: its names are read once, while nothing has been read.
  useEffect(() => { if (subsStatus === "idle") void useSubscriptions.getState().load(); }, [subsStatus]);
  return useMemo(() => {
    const shared = duplicateLabels(proxies);
    const byId = proxiesById(proxies);
    const subNames = new Map<string, string>(subs.map((x) => [x.id, x.name] as const));
    // A chain's hint: its hop count and exit, or that a hop is gone.
    const chainHint = (p: ProxyEntry): string => {
      const links = chainOf(p, byId);
      const exit = exitOf(p, byId);
      if (!exit || links.some((l) => l.missing)) return t("chainHint.hopDeleted");
      const n = links.length;
      return t("chainHint.hops", { n, name: proxyLabel(exit) });
    };
    // A node's route as its hint: its subscription, if it has one.
    const routeOf = (p: ProxyEntry): string | null => {
      const sub = p.subscription ? subNames.get(p.subscription) : undefined;
      return sub ? t("settings.proxySubscription", { name: sub }) : null;
    };
    return [
      { value: "", label: t("proxySelect.directConnection") },
      ...(value && !proxies.some((p) => p.id === value)
        ? [{ value, label: team ? t("profileRow.proxyHidden") : t("profileRow.proxyMissing"), disabled: true }]
        : []),
      ...proxies.map((p) => {
        const label = proxyLabel(p);
        const isShared = shared.has(label);
        const refused = team && p.id !== value ? bindRefusal(p.id) : null;
        const chain = isChain(p);
        // The address is the hint unless the route says more; a shared name keeps its address.
        const route = routeOf(p);
        const hint = chain
          ? chainHint(p)
          : isShared
            ? proxyAddressHint(p, true)
            : route ?? (label !== `${p.host}:${p.port}` ? proxyAddressHint(p, false) : undefined);
        // A chain's flag is its exit's country.
        const cc = chain ? exitOf(p, byId)?.country : p.country;
        const hops = chain ? [t("proxyChain.kind"), ...chainOf(p, byId).flatMap((l) => (l.proxy ? [proxyLabel(l.proxy)] : []))] : [];
        return {
          value: p.id,
          label,
          hint: refused ?? hint,
          keywords: [p.host, p.country ?? "", p.kind, subNames.get(p.subscription ?? "") ?? "", kindShort(p.kind), ...hops].filter(Boolean),
          icon: <ProxyFlag cc={cc} height={14} />,
          ...(refused ? { disabled: true } : {}),
        };
      }),
    ];
    // `read`: the access the refusals are judged by.
  }, [proxies, value, t, team, read, subs]);
}
