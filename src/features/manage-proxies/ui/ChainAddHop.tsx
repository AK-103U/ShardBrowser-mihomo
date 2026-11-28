import { useMemo, useRef, useState } from "react";
import { Button, Combobox, Popover } from "@proxyshard/shardx-ui-kit";
import { AddIcon } from "../../../shared/icons";
import { ProxyFlag } from "../../../shared/ui/ProxyFlag";
import { useT } from "../../../shared/i18n";
import { canBeHop, kindShort, proxyLabel, type ProxyEntry } from "../../../entities/proxy";

/// The Add a hop button and its picker: any proxy that may be a hop and is
/// not in the chain yet. Picking one appends it as the last hop.
export function ChainAddHop({ hops, proxies, disabled, onAdd }: {
  hops: string[];
  proxies: readonly ProxyEntry[];
  disabled: boolean;
  onAdd: (id: string) => void;
}) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLButtonElement>(null);
  // Built only while the picker is open, as the proxy row's picker is.
  const options = useMemo(() => {
    if (!open) return [];
    const taken = new Set(hops);
    return proxies
      .filter((p) => canBeHop(p) && !taken.has(p.id))
      .map((p) => ({
        value: p.id,
        label: proxyLabel(p),
        hint: `${kindShort(p.kind)}, ${p.host}:${p.port}`,
        icon: <ProxyFlag cc={p.country} height={14} />,
        keywords: [p.host, p.country, p.kind, kindShort(p.kind)].filter(Boolean),
      }));
  }, [open, proxies, hops]);

  return (
    <>
      <Button
        ref={anchor}
        variant="neutral"
        mode="ghost"
        size="3xsmall"
        className="w-fit"
        disabled={disabled}
        aria-expanded={open}
        leftIcon={<AddIcon className="size-3.5" />}
        onClick={() => setOpen((v) => !v)}
      >
        {t("chainDialog.addHop")}
      </Button>
      <Popover
        open={open}
        onOpenChange={setOpen}
        anchorRef={anchor}
        align="start"
        aria-label={t("chainDialog.addHop")}
      >
        <div className="w-[320px]">
          <Combobox
            aria-label={t("chainDialog.pickHop")}
            options={options}
            autoFocus
            emptyText={t("chainDialog.noCandidates")}
            onChange={(id: string) => { setOpen(false); onAdd(id); }}
          />
        </div>
      </Popover>
    </>
  );
}
