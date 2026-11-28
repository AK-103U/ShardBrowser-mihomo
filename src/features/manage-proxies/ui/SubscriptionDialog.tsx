import { useEffect, useState } from "react";
import { DialogModal, useLatched } from "@proxyshard/shardx-ui-kit";
import { useDialogLife } from "../../../shared/lib/useDialogLife";
import { toast } from "../../../shared/model/toast";
import { useT } from "../../../shared/i18n";
import { proxySubSave, useProxy, useSubscriptions, type ProxySubscription } from "../../../entities/proxy";
import { DIRECT, SubscriptionFields, type SubForm } from "./SubscriptionFields";

const URL_OK = /^https?:\/\/\S+$/i;

/// Edit subscription: its link, name, update schedule, the proxy it is read
/// through and the add-new-nodes choice. Open while `useSubscriptions().editing`
/// holds an id; nothing is written until Save. The body is kept through its exit.
export function SubscriptionDialog() {
  const editing = useSubscriptions((s) => s.editing);
  const life = useDialogLife(editing != null);
  const shown = useLatched(editing);
  if (!life.mounted || !shown) return null;
  // Keyed so each opening starts from the subscription as it is now.
  return <SubscriptionEditBody key={life.session} id={shown} open={editing != null} />;
}

function formOf(s: ProxySubscription): SubForm {
  return { url: s.url, name: s.name, interval: s.interval_hours, via: s.via ?? DIRECT, autoAdd: s.auto_add };
}

function SubscriptionEditBody({ id, open }: { id: string; open: boolean }) {
  const t = useT();
  const proxies = useProxy((s) => s.proxies);
  const stored = useSubscriptions((s) => s.subs.find((x) => x.id === id));
  // What it opened with: the form is compared with it to know what changed.
  const [opened] = useState(() => useSubscriptions.getState().subs.find((x) => x.id === id));
  const [form, setForm] = useState<SubForm | null>(() => (opened ? formOf(opened) : null));
  const [saving, setSaving] = useState(false);

  const close = () => useSubscriptions.getState().setEditing(null);
  // Deleted while it is open: nothing to save, so the dialog closes.
  useEffect(() => {
    if (open && !stored && !saving) close();
  }, [open, stored, saving]);

  if (!opened || !form) return null;

  const patch = (p: Partial<SubForm>) => setForm((f) => (f ? { ...f, ...p } : f));
  const base = formOf(opened);
  const changed =
    form.url.trim() !== base.url ||
    form.name.trim() !== base.name ||
    form.interval !== base.interval ||
    form.via !== base.via ||
    form.autoAdd !== base.autoAdd;
  const urlOk = URL_OK.test(form.url.trim());
  const canSave = changed && urlOk && form.name.trim() !== "" && !saving;

  const save = async () => {
    if (!canSave) return;
    setSaving(true);
    const name = form.name.trim();
    try {
      await proxySubSave({
        ...opened,
        url: form.url.trim(),
        name,
        interval_hours: form.interval,
        via: form.via === DIRECT ? null : form.via,
        auto_add: form.autoAdd,
      });
      await useSubscriptions.getState().load();
      toast.saved(t("editProxy.saved", { name }));
      close();
    } catch (e) {
      toast.fail({ title: t("proxySub.saveFailed"), detail: e });
    } finally {
      setSaving(false);
    }
  };

  return (
    <DialogModal
      open={open}
      onClose={close}
      dirty={changed}
      title={t("editProxy.title", { name: opened.name || opened.url })}
      confirmLabel={t("editProxy.save")}
      onConfirm={save}
      isDisabled={!canSave}
      isLoading={saving}
      cancelLabel={t("proxyBulkImporter.cancel")}
      onCancel={close}
    >
      <div className="flex flex-col gap-3 py-2">
        <SubscriptionFields
          value={form}
          onChange={patch}
          proxies={proxies}
          urlError={form.url.trim() && !urlOk ? t("proxySub.urlInvalid") : undefined}
        />
      </div>
    </DialogModal>
  );
}
