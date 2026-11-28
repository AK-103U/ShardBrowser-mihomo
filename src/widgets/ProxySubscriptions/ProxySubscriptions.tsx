import { useEffect, useId, useMemo, useRef, useState } from "react";
import { AlertModal, Button, cardClass, cn, IconButton, Menu, ProgressBar, Tooltip, type MenuItem } from "@proxyshard/shardx-ui-kit";
import { AddIcon, CopyIcon, DeleteIcon, EditIcon, MoreIcon, RefreshIcon } from "../../shared/icons";
import { appLocale, useT, type T } from "../../shared/i18n";
import { fmtBytes, fmtList } from "../../shared/lib/format";
import { explainError } from "../../shared/lib/errors";
import { copySecret } from "../../shared/lib/clipboard";
import { fmtRelative, stampMs } from "../../shared/lib/utils";
import { useNow } from "../../shared/lib/useNow";
import { toast } from "../../shared/model/toast";
import { FoldHeading } from "../../shared/ui/FoldHeading";
import { chainsUsing, proxySubDelete, useProxy, useSubscriptions, type ProxyEntry, type ProxySubscription } from "../../entities/proxy";

const FOLD_KEY = "shardx.proxies.subscriptionsFolded";
/** Tiles at least this wide, with the grid's gap (`gap-2.5`), as Overview's cards. */
const TILE_MIN = 300;

const loadFolded = (): boolean => {
  try { return localStorage.getItem(FOLD_KEY) === "1"; } catch { return false; }
};
const saveFolded = (folded: boolean) => {
  try { localStorage.setItem(FOLD_KEY, folded ? "1" : "0"); } catch { /* private mode */ }
};

/** The subscription's expiry day in the UI language, "Mar 1, 2027". */
const fmtExpiry = (stamp: string): string => {
  const ms = stampMs(stamp);
  return ms === null ? "" : new Intl.DateTimeFormat(appLocale(), { year: "numeric", month: "short", day: "numeric" }).format(ms);
};

/** "1 node" or "6 nodes" (a count's word, as the list's Used by line). */
const nodesWord = (t: T, n: number) => (n === 1 ? t("proxySubs.nodesOne") : t("proxySubs.nodesMany", { n }));

/// The Proxies page's subscriptions: a folding section above the list, one
/// tile per subscription. A tile's body toggles the subscription filter; its
/// Update and More buttons act on the subscription itself. Renders nothing
/// without a subscription.
export function ProxySubscriptions() {
  const t = useT();
  const subs = useSubscriptions((s) => s.subs);
  const updating = useSubscriptions((s) => s.updating);
  const proxies = useProxy((s) => s.proxies);
  const profiles = useProxy((s) => s.profiles);
  const filter = useProxy((s) => s.filters.subscription);
  const setFilters = useProxy((s) => s.setFilters);
  const now = useNow();
  const [folded, setFolded] = useState(loadFolded);
  const [deleting, setDeleting] = useState<ProxySubscription | null>(null);
  const contentId = useId();
  const labelId = useId();

  // A subscription's nodes are the proxies that carry its id.
  const nodesOf = useMemo(() => {
    const m = new Map<string, number>();
    for (const p of proxies) if (p.subscription) m.set(p.subscription, (m.get(p.subscription) ?? 0) + 1);
    return m;
  }, [proxies]);

  // A filter on a subscription this space does not have (it was deleted, or
  // the person moved to another space) would hide every row for no reason
  // on screen: it goes, once the list of subscriptions is read.
  const ready = useSubscriptions((s) => s.status === "ready");
  useEffect(() => {
    if (ready && filter && filter !== "manual" && !subs.some((s) => s.id === filter)) setFilters({ subscription: "" });
  }, [ready, filter, subs, setFilters]);

  if (subs.length === 0) return null;

  const toggle = () => { const next = !folded; setFolded(next); saveFolded(next); };

  const update = async (sub: ProxySubscription) => {
    try {
      const r = await useSubscriptions.getState().update(sub.id);
      const changed = r.added + r.changed + r.removed;
      toast.ok(changed === 0
        ? t("proxySubs.updatedNone", { name: sub.name })
        : t("proxySubs.updated", { name: sub.name, added: r.added, changed: r.changed, removed: r.removed }));
    } catch (e) {
      toast.fail({ title: t("proxySubs.updateFailed", { name: sub.name }), detail: e });
    }
  };

  const copyLink = (sub: ProxySubscription) => {
    copySecret(sub.url)
      .then(() => toast.ok(t("proxySubs.linkCopied")))
      .catch((e) => toast.fail({ title: t("proxySubs.copyFailed"), detail: e }));
  };

  const confirmDelete = async (sub: ProxySubscription) => {
    setDeleting(null);
    try {
      await proxySubDelete(sub.id);
    } catch (e) {
      toast.fail({ title: t("proxySubs.deleteFailed", { name: sub.name }), detail: e });
      return;
    }
    // A filter on the subscription just deleted would hide every row.
    if (useProxy.getState().filters.subscription === sub.id) setFilters({ subscription: "" });
    await useProxy.getState().reload();
    await useSubscriptions.getState().load();
    toast.ok(t("proxySubs.deleted", { name: sub.name }));
  };

  return (
    <section data-proxy-subscriptions className="flex shrink-0 flex-col">
      {/* The heading row's height as Overview's section headings; folded, it keeps the gap below. */}
      <div className={cn("flex h-[24px] items-center justify-between gap-2 box-content", folded && "pb-2")}>
        <FoldHeading
          label={t("proxySubs.title")}
          labelId={labelId}
          open={!folded}
          controls={contentId}
          onToggle={toggle}
          after={<>{" "}<span data-subscriptions-count className="tabular-nums">{subs.length}</span></>}
        />
        <Button
          variant="neutral"
          mode="ghost"
          size="3xsmall"
          leftIcon={<AddIcon className="size-3.5" />}
          onClick={() => useSubscriptions.getState().openImporter("subscription")}
        >
          {t("proxySubs.add")}
        </Button>
      </div>
      <div
        id={contentId}
        role="group"
        aria-labelledby={labelId}
        className={cn("grid gap-2.5 pt-1 pb-2", folded && "hidden")}
        style={{ gridTemplateColumns: `repeat(auto-fill, minmax(${TILE_MIN}px, 1fr))` }}
      >
        {subs.map((sub) => (
          <SubscriptionTile
            key={sub.id}
            sub={sub}
            nodes={nodesOf.get(sub.id) ?? 0}
            now={now}
            on={filter === sub.id}
            busy={!!updating[sub.id]}
            onFilter={() => setFilters({ subscription: filter === sub.id ? "" : sub.id })}
            onUpdate={() => void update(sub)}
            onEdit={() => useSubscriptions.getState().setEditing(sub.id)}
            onCopy={() => copyLink(sub)}
            onDelete={() => setDeleting(sub)}
          />
        ))}
      </div>
      {deleting && (
        <DeleteSubscription
          sub={deleting}
          proxies={proxies}
          profileNames={profiles}
          onCancel={() => setDeleting(null)}
          onConfirm={() => void confirmDelete(deleting)}
        />
      )}
    </section>
  );
}

/// One subscription: its name, its nodes and updated time (or why the last
/// update failed), its traffic when the provider says, and its buttons.
function SubscriptionTile({ sub, nodes, now, on, busy, onFilter, onUpdate, onEdit, onCopy, onDelete }: {
  sub: ProxySubscription;
  nodes: number;
  now: number;
  on: boolean;
  busy: boolean;
  onFilter: () => void;
  onUpdate: () => void;
  onEdit: () => void;
  onCopy: () => void;
  onDelete: () => void;
}) {
  const t = useT();
  const [menuOpen, setMenuOpen] = useState(false);
  const moreRef = useRef<HTMLButtonElement>(null);
  const hasUsage = sub.total_bytes !== null && sub.used_bytes !== null && sub.total_bytes > 0;
  const usage = hasUsage
    ? sub.expires_at
      ? t("proxySubs.usageExpires", { used: fmtBytes(sub.used_bytes!), total: fmtBytes(sub.total_bytes!), date: fmtExpiry(sub.expires_at) })
      : t("proxySubs.usage", { used: fmtBytes(sub.used_bytes!), total: fmtBytes(sub.total_bytes!) })
    : "";
  const updatedAt = sub.updated_at ? fmtRelative(sub.updated_at, now, false) : "";
  const meta = updatedAt
    ? t("proxySubs.meta", { nodes: nodesWord(t, nodes), when: updatedAt })
    : t("proxySubs.metaNever", { nodes: nodesWord(t, nodes) });
  const items: MenuItem[] = [
    { label: t("proxySubs.edit"), icon: <EditIcon className="size-3.5" />, onSelect: onEdit },
    { label: t("proxySubs.copyLink"), icon: <CopyIcon className="size-3.5" />, onSelect: onCopy },
    { type: "separator" },
    { label: t("proxySubs.delete"), icon: <DeleteIcon className="size-3.5" />, danger: true, onSelect: onDelete },
  ];
  return (
    <>
      {/* The tile's body toggles the filter; a click on one of its buttons does not. */}
      <div
        data-subscription-tile={sub.id}
        data-selected={on || undefined}
        onClick={(e) => { if (!(e.target as HTMLElement).closest("[data-tile-action]")) onFilter(); }}
        className={cn(cardClass({ interactive: true, selected: on }), "flex min-w-0 flex-col gap-1.5 px-2.5 py-2")}
      >
        <div className="flex min-w-0 items-start gap-2">
          {/* eslint-disable-next-line no-restricted-syntax -- the tile's keyboard stop holds its two lines; the kit Button's height and type role would replace them */}
          <button type="button" data-tile-main aria-pressed={on} className="flex min-w-0 flex-1 cursor-pointer flex-col text-left focus-visible:outline-hidden">
            <Tooltip content={sub.name} whenTruncated warm={false}>
              <span className="truncate text-ui text-text-strong-950">{sub.name}</span>
            </Tooltip>
            {sub.error ? (
              <span data-sub-error className="flex min-w-0 flex-col text-secondary text-error-text">
                <span>{t("proxySubs.failed")}</span>
                <span className="truncate">{explainError(sub.error) ?? sub.error}</span>
              </span>
            ) : (
              <span data-sub-meta className="truncate text-secondary text-text-soft-400">{meta}</span>
            )}
          </button>
          <IconButton
            variant="neutral"
            mode="ghost"
            size="3xsmall"
            label={t("proxySubs.update")}
            icon={<RefreshIcon className="size-3.5" />}
            isLoading={busy}
            data-tile-action=""
            className="shrink-0"
            onClick={onUpdate}
          />
          <IconButton
            ref={moreRef}
            variant="neutral"
            mode="ghost"
            size="3xsmall"
            label={t("proxySubs.more", { name: sub.name })}
            icon={<MoreIcon className="size-3.5" />}
            aria-haspopup="menu"
            aria-expanded={menuOpen}
            data-tile-action=""
            className="shrink-0"
            onClick={() => setMenuOpen((v) => !v)}
          />
        </div>
        {hasUsage && (
          <div className="flex min-w-0 flex-col gap-1">
            <ProgressBar aria-label={t("proxySubs.usageBar", { name: sub.name })} value={sub.used_bytes!} max={sub.total_bytes!} />
            <span data-sub-usage className="truncate text-secondary text-text-soft-400">{usage}</span>
          </div>
        )}
      </div>
      {/* Outside the tile, so a click in the menu does not toggle the filter through React's tree. */}
      <Menu open={menuOpen} onOpenChange={setMenuOpen} anchor={moreRef} align="end" aria-label={t("proxySubs.more", { name: sub.name })} items={items} />
    </>
  );
}

/// Delete a subscription and its nodes. The body names what the nodes
/// break: the profiles bound to them, and the chains that run through them.
function DeleteSubscription({ sub, proxies, profileNames, onCancel, onConfirm }: {
  sub: ProxySubscription;
  proxies: ProxyEntry[];
  profileNames: { id: string; name: string; proxy_id: string | null }[];
  onCancel: () => void;
  onConfirm: () => void;
}) {
  const t = useT();
  const nodes = proxies.filter((p) => p.subscription === sub.id);
  const ids = new Set(nodes.map((p) => p.id));
  const bound = profileNames.filter((pr) => pr.proxy_id && ids.has(pr.proxy_id));
  // Each chain once, however many of its hops are this subscription's nodes.
  const chains = [...new Map(nodes.flatMap((n) => chainsUsing(n.id, proxies)).map((c) => [c.id, c])).values()];
  const list = (names: string[]) => fmtList(names);
  return (
    <AlertModal
      open
      onClose={onCancel}
      status="error"
      title={t("proxySubs.deleteTitle", { name: sub.name, nodes: nodesWord(t, nodes.length) })}
      description={
        bound.length > 0 || chains.length > 0 ? (
          <span data-delete-subscription className="flex flex-col gap-2">
            {bound.length > 0 && (
              <span className="block break-words">
                {bound.length === 1
                  ? t("proxySubs.deleteProfilesOne", { names: list(bound.map((pr) => pr.name)) })
                  : t("proxySubs.deleteProfilesMany", { n: bound.length, names: list(bound.map((pr) => pr.name)) })}
              </span>
            )}
            {chains.length > 0 && (
              <span className="block break-words">
                {chains.length === 1
                  ? t("proxySubs.deleteChainsOne", { names: list(chains.map((c) => c.name)) })
                  : t("proxySubs.deleteChainsMany", { n: chains.length, names: list(chains.map((c) => c.name)) })}
              </span>
            )}
          </span>
        ) : undefined
      }
      cancelLabel={t("confirm.cancel")}
      onCancel={onCancel}
      confirmVariant="error"
      confirmLabel={t("commands.delete")}
      onConfirm={onConfirm}
    />
  );
}
