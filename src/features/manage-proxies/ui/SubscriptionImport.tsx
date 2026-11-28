import { useEffect, useMemo, useRef, useState } from "react";
import { Badge, Button, Checkbox, Input, ProgressBar, Tooltip } from "@proxyshard/shardx-ui-kit";
import { CountryFlag } from "../../../shared/ui/CountryFlag";
import { ProtocolPill } from "../../../shared/ui/ProtocolPill";
import { WindowedRows } from "../../../shared/ui/WindowedRows";
import { explainError } from "../../../shared/lib/errors";
import { fmtBytes } from "../../../shared/lib/format";
import { toast } from "../../../shared/model/toast";
import { appLocale, useT } from "../../../shared/i18n";
import { settingsGet } from "../../../entities/settings";
import { proxySubAdd, proxySubPreview, useProxy, useSubscriptions, type ProxyEntry, type SubscriptionPreview } from "../../../entities/proxy";
import { DIRECT, SubscriptionFields, type SubForm } from "./SubscriptionFields";

/// The Subscription link tab of Add proxies: the link and how it is read,
/// then what the link holds, of which the chosen nodes are added. The
/// dialog keeps this state, so Back and a tab switch lose nothing.
export function useSubscriptionImport(onAdded: () => void) {
  const t = useT();
  const proxies = useProxy((s) => s.proxies);
  const [step, setStep] = useState<"form" | "preview">("form");
  const [form, setForm] = useState<SubForm>({ url: "", name: "", interval: 12, via: DIRECT, autoAdd: true });
  const [reading, setReading] = useState(false);
  const [adding, setAdding] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [preview, setPreview] = useState<SubscriptionPreview | null>(null);
  /// Indexes into `preview.entries` of the nodes that will be added.
  const [picked, setPicked] = useState<Set<number>>(new Set());
  const [filter, setFilter] = useState("");
  // The settings defaults fill in only what the person has not picked yet.
  const touched = useRef({ interval: false, via: false });

  useEffect(() => {
    let alive = true;
    settingsGet().then((s) => {
      if (!alive) return;
      setForm((f) => ({
        ...f,
        interval: touched.current.interval ? f.interval : (s.sub_interval_hours ?? 12),
        via: touched.current.via ? f.via : (s.sub_via ?? DIRECT),
      }));
    }, () => {});
    return () => { alive = false; };
  }, []);

  const patch = (p: Partial<SubForm>) => {
    if ("interval" in p) touched.current.interval = true;
    if ("via" in p) touched.current.via = true;
    setForm((f) => ({ ...f, ...p }));
    setError(null);
  };

  const url = form.url.trim();
  const urlOk = /^https?:\/\/\S+$/i.test(url);
  const via = form.via === DIRECT ? null : form.via;
  const nodeIdx = useMemo(() => (preview ? preview.entries.flatMap((e, i) => (e.info ? [] : [i])) : []), [preview]);
  const infoCount = preview ? preview.entries.length - nodeIdx.length : 0;
  const name = form.name.trim() || preview?.name || url;
  const dirty = url !== "" || form.name.trim() !== "" || step === "preview";

  const read = async () => {
    if (!urlOk || reading) return;
    setReading(true);
    setError(null);
    try {
      const p = await proxySubPreview(url, via);
      setPreview(p);
      setPicked(new Set(p.entries.flatMap((e, i) => (e.info ? [] : [i]))));
      setFilter("");
      setStep("preview");
    } catch (e) {
      setError(explainError(e) ?? t("proxySub.previewFailed"));
    } finally {
      setReading(false);
    }
  };

  const add = async () => {
    if (!preview || adding) return;
    const chosen = preview.entries.filter((_, i) => picked.has(i));
    if (chosen.length === 0) { toast.err(t("proxyBulkImporter.nothingSelected")); return; }
    setAdding(true);
    try {
      await proxySubAdd({
        id: "",
        name,
        url,
        interval_hours: form.interval,
        via,
        auto_add: form.autoAdd,
        updated_at: null,
        error: null,
        used_bytes: preview.used_bytes,
        total_bytes: preview.total_bytes,
        expires_at: preview.expires_at,
      }, chosen);
      await useProxy.getState().reload();
      await useSubscriptions.getState().load();
      const n = chosen.length;
      toast.ok(n === 1 ? t("proxySub.addedOne", { name }) : t("proxySub.added", { name, n }));
      onAdded();
    } catch (e) {
      setError(explainError(e) ?? t("proxySub.addFailed"));
    } finally {
      setAdding(false);
    }
  };

  return {
    t, step, form, patch, proxies, urlOk, reading, adding, error, preview, picked, setPicked, filter, setFilter,
    nodeIdx, infoCount, name, dirty, read, add,
    back: () => { setStep("form"); setError(null); },
  };
}

export type SubscriptionImportState = ReturnType<typeof useSubscriptionImport>;

/// The form step, or the preview step: the link's summary and its nodes.
export function SubscriptionImportBody({ s }: { s: SubscriptionImportState }) {
  if (s.step === "form" || !s.preview) {
    return (
      <SubscriptionFields
        value={s.form}
        onChange={s.patch}
        proxies={s.proxies}
        urlError={s.form.url.trim() && !s.urlOk ? s.t("proxySub.urlInvalid") : undefined}
      />
    );
  }
  return <SubscriptionPreviewStep s={s} preview={s.preview} />;
}

/// The footer's buttons follow the step: Cancel and Preview, or Back and Add.
export function SubscriptionImportFooter({ s, onCancel }: { s: SubscriptionImportState; onCancel: () => void }) {
  const t = useT();
  const chosen = s.picked.size;
  return (
    <>
      {s.error && <span role="alert" className="mr-auto min-w-0 text-secondary text-error-text">{s.error}</span>}
      {s.step === "form" || !s.preview ? (
        <>
          <Button variant="neutral" mode="stroke" size="xsmall" disabled={s.reading} onClick={onCancel}>{t("proxyBulkImporter.cancel")}</Button>
          <Button variant="primary" mode="filled" size="xsmall" disabled={!s.urlOk || s.reading} isLoading={s.reading} onClick={s.read}>
            {s.reading ? t("proxySub.reading") : t("proxySub.preview")}
          </Button>
        </>
      ) : (
        <>
          <Button variant="neutral" mode="stroke" size="xsmall" disabled={s.adding} onClick={s.back}>{t("proxyBulkImporter.back")}</Button>
          <Button variant="primary" mode="filled" size="xsmall" disabled={s.adding || chosen === 0} isLoading={s.adding} onClick={s.add}>
            {chosen === 1 ? t("proxySub.addCountOne") : t("proxySub.addCount", { n: chosen })}
          </Button>
        </>
      )}
    </>
  );
}


/// The provider's expiry date, in the UI language's format ("@<unix seconds>").
function fmtDate(expires: string, lang: string): string | null {
  const sec = Number(expires.replace(/^@/, ""));
  if (!Number.isFinite(sec)) return null;
  return new Date(sec * 1000).toLocaleDateString(lang, { year: "numeric", month: "short", day: "numeric" });
}

function SubscriptionPreviewStep({ s, preview }: { s: SubscriptionImportState; preview: SubscriptionPreview }) {
  const t = useT();
  const lang = appLocale();
  const { nodeIdx, infoCount, picked, setPicked, filter, setFilter, name } = s;
  const nodeCount = nodeIdx.length;

  const nodesText = nodeCount === 1 ? t("proxySub.nodesOne") : t("proxySub.nodes", { n: nodeCount });
  const infoText = infoCount === 1 ? t("proxySub.infoEntriesOne") : t("proxySub.infoEntries", { n: infoCount });
  const summary = infoCount > 0 ? t("proxySub.summary", { nodes: nodesText, info: infoText }) : nodesText;

  const used = preview.used_bytes ?? 0;
  const total = preview.total_bytes;
  const date = preview.expires_at ? fmtDate(preview.expires_at, lang) : null;
  const traffic = total == null ? null : date
    ? t("proxySub.trafficExpiry", { used: fmtBytes(used), total: fmtBytes(total), date })
    : t("proxySub.trafficNoExpiry", { used: fmtBytes(used), total: fmtBytes(total) });

  // The filter narrows the rows; info entries stay, since they say nothing about the nodes.
  const q = filter.trim().toLowerCase();
  const visible = useMemo(() => preview.entries.flatMap((e, i) => {
    if (e.info) return [i];
    if (!q) return [i];
    return `${e.name} ${e.host}:${e.port} ${e.kind}`.toLowerCase().includes(q) ? [i] : [];
  }), [preview, q]);
  const visibleNodes = visible.filter((i) => !preview.entries[i].info);
  const allVisible = visibleNodes.length > 0 && visibleNodes.every((i) => picked.has(i));

  const toggle = (i: number) => setPicked((p) => {
    const next = new Set(p);
    if (next.has(i)) next.delete(i); else next.add(i);
    return next;
  });
  const toggleAll = (on: boolean) => setPicked((p) => {
    const next = new Set(p);
    for (const i of visibleNodes) { if (on) next.add(i); else next.delete(i); }
    return next;
  });

  return (
    <div className="flex min-h-0 flex-col gap-3">
      <div className="flex flex-col gap-2 rounded-control bg-bg-weak-50 p-3">
        <span className="text-text-strong-950 font-medium">{name}</span>
        <span className="text-secondary text-text-sub-600">{summary}</span>
        {!!preview.skipped?.length && (
          <div role="status" className="text-secondary text-text-sub-600">
            <span>{t("proxySub.skipped", { n: preview.skipped.length })}</span>
            <ul className="m-0 list-disc pl-5">
              {preview.skipped.slice(0, 5).map((reason, i) => <li key={i}>{reason}</li>)}
            </ul>
          </div>
        )}
        {total != null && traffic && (
          <div className="flex flex-col gap-1.5">
            <ProgressBar value={used} max={total} aria-label={traffic} />
            <span className="text-secondary text-text-sub-600">{traffic}</span>
          </div>
        )}
      </div>
      <div className="flex items-center gap-3">
        <div className="min-w-0 flex-1">
          <Input
            label={t("proxySub.filter")}
            inputSize="xsmall"
            wrapperClassName="gap-[6px]"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
          />
        </div>
      </div>
      <Checkbox
        checked={allVisible}
        disabled={visibleNodes.length === 0}
        label={t("proxyBulkImporter.selectedCount", { n: picked.size, total: nodeCount })}
        onChange={(e) => toggleAll(e.target.checked)}
      />
      <WindowedRows
        className="max-h-[320px] overflow-y-auto py-2 overflow-x-hidden tile"
        count={visible.length}
        estimate={37}
        keyOf={(i) => String(visible[i])}
        row={(i) => {
          const idx = visible[i];
          const e = preview.entries[idx];
          return <SubscriptionRow key={idx} e={e} checked={picked.has(idx)} onToggle={() => toggle(idx)} />;
        }}
      />
    </div>
  );
}

/// One node of the subscription, or an info entry (never added, so no box to tick).
function SubscriptionRow({ e, checked, onToggle }: {
  e: ProxyEntry & { info?: boolean };
  checked: boolean;
  onToggle: () => void;
}) {
  const t = useT();
  if (e.info) {
    return (
      <div className="grid grid-cols-[20px_minmax(0,1fr)] items-center gap-2.5 px-cell py-1.5 text-secondary text-text-soft-400">
        <Checkbox checked={false} disabled aria-label={e.name} />
        <div className="flex min-w-0 items-center gap-2">
          <span className="min-w-0 overflow-hidden text-ellipsis whitespace-nowrap">{e.name}</span>
          <Tooltip content={t("proxySub.infoTip")}>
            <Badge color="gray" size="small">{t("proxySub.infoBadge")}</Badge>
          </Tooltip>
        </div>
      </div>
    );
  }
  return (
    <div
      // A click anywhere on the row toggles its box, as in the paste list.
      onClick={(ev) => { if (!(ev.target as HTMLElement).closest("label,input,button,a,select")) onToggle(); }}
      className="row-line row-line-hover relative grid cursor-pointer grid-cols-[20px_72px_minmax(0,1fr)] items-center gap-2.5 px-cell py-1.5 text-secondary"
    >
      <Checkbox checked={checked} aria-label={`${e.name || e.host}`} onChange={onToggle} />
      <ProtocolPill kind={e.kind} />
      <div className="flex min-w-0 items-center gap-2">
        {e.country && <CountryFlag cc={e.country} />}
        <span className="min-w-0 overflow-hidden text-ellipsis whitespace-nowrap text-text-strong-950">{e.name || `${e.host}:${e.port}`}</span>
        {e.name && <span className="min-w-0 overflow-hidden text-ellipsis whitespace-nowrap text-mono text-text-soft-400">{e.host}:{e.port}</span>}
      </div>
    </div>
  );
}
