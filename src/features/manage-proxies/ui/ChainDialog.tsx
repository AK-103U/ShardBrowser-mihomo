import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Alert, Button, DialogModal, Input, useLatched } from "@proxyshard/shardx-ui-kit";
import { isMod } from "../../../shared/lib/keyboard";
import { commitFocusedField } from "../../../shared/lib/commitField";
import { useDialogLife } from "../../../shared/lib/useDialogLife";
import { storeBus } from "../../../shared/lib/storeBus";
import { toast } from "../../../shared/model/toast";
import { useUnsaved } from "../../../shared/model/unsaved";
import { Field } from "../../../shared/ui/Field";
import { ProxyFlag } from "../../../shared/ui/ProxyFlag";
import { useT } from "../../../shared/i18n";
import {
  chainProblem, proxiesById, proxyLabel, proxySave, useChainEditor, useMaxHops, useProxy, type ProxyEntry,
} from "../../../entities/proxy";
import { ChainAddHop } from "./ChainAddHop";
import { ChainHops } from "./ChainHops";
import { ConfigPreview } from "./ConfigPreview";

/// Chain editor (F): one dialog makes a chain from proxies, or changes one.
/// Opened by useChainEditor (More menu, bulk bar, Peek); nothing is written
/// until Save. Mounted once by the Proxies page.
export function ChainDialog() {
  const editing = useChainEditor((s) => s.editing);
  const life = useDialogLife(editing != null);
  const shown = useLatched(editing);
  if (!life.mounted || !shown) return null;
  // Keyed so each opening starts from the chain as it is now.
  return <ChainBody key={life.session} editing={shown} open={editing != null} />;
}

const PROBLEM_KEY = {
  tooFew: "chainDialog.problemTooFew",
  missing: "chainDialog.problemMissing",
  tooMany: "chainDialog.problemTooMany",
  duplicate: "chainDialog.problemOther",
  nested: "chainDialog.problemOther",
} as const;

function ChainBody({ editing, open }: { editing: { id: string | null; hops: string[] }; open: boolean }) {
  const t = useT();
  const proxies = useProxy((s) => s.proxies);
  const max = useMaxHops();
  const byId = useMemo(() => proxiesById(proxies), [proxies]);
  const close = () => useChainEditor.getState().close();
  // What it opened with: the chain as stored, or the hops it was started from.
  const [opened] = useState(() => {
    const stored = editing.id ? useProxy.getState().proxies.find((p) => p.id === editing.id) : undefined;
    return { stored, hops: stored ? stored.hops ?? [] : editing.hops, name: stored?.name ?? "", notes: stored?.notes ?? "" };
  });
  const isNew = !opened.stored;
  const [name, setName] = useState(opened.name);
  const [hops, setHops] = useState<string[]>(opened.hops);
  const [notes, setNotes] = useState(opened.notes);
  const [status, setStatus] = useState<"idle" | "saving" | "error">("idle");
  const nameRef = useRef<HTMLInputElement>(null);
  const busy = useRef(false);

  // A chain that was asked for by id and is gone: nothing to edit.
  const gone = !!editing.id && !opened.stored;
  useEffect(() => { if (open && gone) close(); }, [open, gone]); // eslint-disable-line react-hooks/exhaustive-deps

  // A chain's automatic name: its first and last hops' names.
  const autoOf = (ids: string[]): string => {
    const first = byId.get(ids[0]);
    const last = byId.get(ids[ids.length - 1]);
    return first && last ? t("chainDialog.autoName", { first: proxyLabel(first), last: proxyLabel(last) }) : "";
  };
  const auto = autoOf(hops);
  const finalName = name.trim() || auto;
  const openedName = opened.stored ? opened.stored.name || autoOf(opened.hops) : "";

  const hopsChanged = JSON.stringify(hops) !== JSON.stringify(opened.hops);
  const dirty = hopsChanged || name.trim() !== opened.name.trim() || notes !== opened.notes;
  // The limit is checked against the hops a chain had, so a chain already over a lowered limit may still lose hops.
  const problem = chainProblem(hops, byId, max, isNew ? [] : opened.hops);
  const saving = status === "saving";
  const canSave = !problem && (isNew || dirty) && !saving;
  const atLimit = hops.length >= max;
  const overLimit = hops.length > max;
  const last = hops.length ? byId.get(hops[hops.length - 1]) : undefined;

  // The chain as it would be saved: the preview and Save write the same thing.
  const entry: ProxyEntry = opened.stored
    ? { ...opened.stored, name: finalName, hops, notes }
    : { id: "", kind: "chain", name: finalName, hops, host: "", port: 0, username: "", password: "", country: "", notes };

  const save = async (): Promise<boolean> => {
    if (busy.current || !canSave) return false;
    busy.current = true;
    setStatus("saving");
    try {
      const saved = await proxySave(entry);
      await useProxy.getState().reload();
      // This store has just reloaded: only the Profiles side reads them again.
      storeBus.emit("proxies", "proxies");
      busy.current = false;
      close();
      if (isNew) {
        toast.ok(t("chainDialog.created", { name: finalName }));
        // A new chain opens in Peek, where its route is.
        useProxy.getState().openPeek(saved.id);
      } else {
        toast.saved(t("editProxy.saved", { name: finalName }));
      }
      // Other hops, or the same in another order, make the last test (its
      // per-hop times, its exit and IP) about a route that no longer is:
      // the new one is tested at once, as Peek's Test now does.
      const hopsChanged = isNew || (opened?.hops ?? []).join("\n") !== saved.hops?.join("\n");
      if (hopsChanged) void useProxy.getState().testProxy(saved, true);
      return true;
    } catch (e) {
      busy.current = false;
      setStatus("error");
      toast.fail({ title: t("chainDialog.saveFailed"), detail: e });
      return false;
    }
  };

  // Every exit the dialog cannot see (a page change, quitting) asks first.
  useUnsaved(open && dirty ? { id: "chain-editor", label: finalName, save, discard: close } : null);

  // Cmd/Ctrl+S saves, as EditProxyDialog does: the dialog listens for it itself.
  const latest = useRef({ canSave, save });
  useLayoutEffect(() => { latest.current = { canSave, save }; });
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (!isMod(e) || e.altKey || e.shiftKey || e.key.toLowerCase() !== "s") return;
      e.preventDefault();
      commitFocusedField();
      if (!e.repeat && latest.current.canSave) void latest.current.save();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [open]);

  if (gone) return null;

  const title = isNew ? t("chainDialog.title") : t("editProxy.title", { name: openedName });
  const note = status === "error" ? (
    <span role="alert" className="text-error-text">{t("chainDialog.saveFailed")}</span>
  ) : saving ? null
    : problem ? t(PROBLEM_KEY[problem])
    : !isNew && !dirty ? t("editProxy.noChanges")
    : null;

  return (
    <DialogModal
      open={open}
      onOpenChange={(o) => { if (!o) close(); }}
      title={title}
      dirty={dirty}
      initialFocusRef={nameRef}
      onConfirm={() => { commitFocusedField(); void latest.current.save(); }}
      confirmLabel={t("editProxy.save")}
      isLoading={saving}
      isDisabled={!canSave}
      footerNote={note}
    >
      <fieldset disabled={saving} className="m-0 min-w-0 border-0 p-0">
        <div className="flex flex-col gap-4 py-4">
          <Input
            ref={nameRef}
            label={t("proxyEditor.nameLabel")}
            inputSize="xsmall"
            wrapperClassName="gap-[6px]"
            placeholder={auto}
            value={name}
            onChange={(e) => { setName(e.target.value); if (status === "error") setStatus("idle"); }}
          />
          <div className="flex flex-col gap-2">
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-baseline gap-2">
                <span className="text-ui text-text-strong-950">{t("chainDialog.hops")}</span>
                <span className="text-secondary text-text-soft-400">{t("chainDialog.count", { n: hops.length, max })}</span>
              </div>
              <Button
                variant="neutral"
                mode="stroke"
                size="3xsmall"
                disabled={hops.length < 2}
                onClick={() => setHops([...hops].reverse())}
              >
                {t("chainDialog.reverse")}
              </Button>
            </div>
            <ChainHops
              hops={hops}
              byId={byId}
              onChange={(next) => { setHops(next); if (status === "error") setStatus("idle"); }}
            />
            <ChainAddHop
              hops={hops}
              proxies={proxies}
              disabled={atLimit}
              onAdd={(id) => setHops([...hops, id])}
            />
            {overLimit ? (
              <Alert status="warning">{t("chainDialog.overLimit", { n: hops.length, max })}</Alert>
            ) : atLimit ? (
              <p className="m-0 text-secondary text-text-soft-400">{t("chainDialog.limitReached", { max })}</p>
            ) : null}
          </div>
          <div className="flex flex-col gap-2">
            <p className="m-0 text-secondary text-text-soft-400">{t("chainDialog.help")}</p>
            {last && (
              <div className="flex items-center gap-2 text-secondary text-text-sub-600">
                <ProxyFlag cc={last.country} height={14} />
                <span>{t("chainDialog.exit", { name: proxyLabel(last) })}</span>
              </div>
            )}
          </div>
          <Field label={t("proxyPeek.notes")} value={notes} onChange={(v) => setNotes(v)} />
          {hops.length >= 2 && <ConfigPreview draft={entry} />}
        </div>
      </fieldset>
    </DialogModal>
  );
}
