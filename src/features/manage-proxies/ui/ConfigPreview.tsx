import { useEffect, useState } from "react";
import { Button, CopyButton, Switch } from "@proxyshard/shardx-ui-kit";
import { ChevronDownIcon } from "../../../shared/icons";
import { clip, copySecret } from "../../../shared/lib/clipboard";
import { useT } from "../../../shared/i18n";
import { mihomoConfigPreview, type ProxyEntry } from "../../../entities/proxy";

/// The Mihomo config the launcher would write for this proxy, shown folded
/// away. It follows the draft as it is now, so the preview is of what Save
/// would write. Secrets stay masked until "Show secrets" is on.
export function ConfigPreview({ draft }: { draft: ProxyEntry }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const [reveal, setReveal] = useState(false);
  const [text, setText] = useState("");
  const [failed, setFailed] = useState(false);
  // The draft as text: an effect keyed on it reads again only when a value changed.
  const snap = JSON.stringify(draft);
  useEffect(() => {
    if (!open) return;
    let alive = true;
    // 300 ms after the last change, so typing does not ask the launcher on every key.
    const timer = setTimeout(() => {
      mihomoConfigPreview(JSON.parse(snap) as ProxyEntry, reveal).then(
        (v) => { if (alive) { setText(v); setFailed(false); } },
        () => { if (alive) setFailed(true); },
      );
    }, 300);
    return () => { alive = false; clearTimeout(timer); };
  }, [open, snap, reveal]);

  return (
    <div className="flex flex-col gap-3">
      <Button
        size="xsmall" mode="ghost" variant="neutral" className="w-fit" aria-expanded={open} onClick={() => setOpen((v) => !v)}
        leftIcon={<ChevronDownIcon aria-hidden="true" className={`size-3.5 shrink-0 transition-transform duration-(--motion-base) ${open ? "rotate-180" : ""}`} />}
      >
        {t("editNode.configToggle")}
      </Button>
      {open && (
        <div className="flex flex-col gap-2">
          <div className="flex items-center justify-between gap-3">
            <Switch label={t("editNode.showSecrets")} checked={reveal} onChange={setReveal} />
            <CopyButton
              disabled={!text}
              onCopy={() => (reveal ? copySecret(text) : clip.write(text)).then(() => undefined)}
            />
          </div>
          <pre className="mono m-0 max-h-[220px] overflow-auto whitespace-pre rounded-surface bg-bg-weak-50 p-3 text-secondary text-text-sub-600">
            {failed ? t("editNode.configFailed") : text}
          </pre>
        </div>
      )}
    </div>
  );
}
