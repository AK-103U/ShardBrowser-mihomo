import { useState, type DragEvent } from "react";
import { IconButton, cn } from "@proxyshard/shardx-ui-kit";
import { AlertIcon, CloseIcon, ComputerIcon, DragHandleIcon, GlobeIcon, SortAscIcon, SortDescIcon } from "../../../shared/icons";
import { ProtocolPill } from "../../../shared/ui/ProtocolPill";
import { ProxyFlag } from "../../../shared/ui/ProxyFlag";
import { useT } from "../../../shared/i18n";
import { proxyLabel, type ProxyEntry } from "../../../entities/proxy";

type Drag = { from: number; at: number };

/// The hops of a chain as a route: this computer, the hops in order, the
/// website. A thin line joins the stops; each hop is a row that can be moved
/// with its buttons or by dragging its grip. A hop whose proxy is gone
/// stays in place as a warning, with only Remove.
export function ChainHops({ hops, byId, onChange }: {
  hops: string[];
  byId: ReadonlyMap<string, ProxyEntry>;
  onChange: (hops: string[]) => void;
}) {
  const t = useT();
  const [drag, setDrag] = useState<Drag | null>(null);

  // `to` is the final index: the hop is taken out, then put back there.
  const move = (from: number, to: number) => {
    if (from === to || to < 0 || to >= hops.length) return;
    const next = [...hops];
    const [id] = next.splice(from, 1);
    next.splice(to, 0, id);
    onChange(next);
  };
  // A drop above the row's middle lands before it, below lands after it.
  const dropAt = (e: DragEvent<HTMLLIElement>, i: number) => {
    const r = e.currentTarget.getBoundingClientRect();
    return e.clientY < r.top + r.height / 2 ? i : i + 1;
  };
  // A drop that would leave the hop where it is shows no line.
  const at = drag?.at ?? -1;
  const dropping = !!drag && at !== drag.from && at !== drag.from + 1;
  const finish = () => {
    if (drag) move(drag.from, drag.at > drag.from ? drag.at - 1 : drag.at);
    setDrag(null);
  };

  return (
    <div className="relative">
      {/* The route's line: from the computer's icon down to the website's. */}
      <span aria-hidden className="pointer-events-none absolute left-[6px] top-[11px] bottom-[11px] border-l border-stroke-sub-300" />
      <ol className="m-0 flex list-none flex-col gap-1 p-0" aria-label={t("chainDialog.hops")}>
        <li className="flex h-[22px] items-center gap-2">
          <ComputerIcon aria-hidden className="size-3.5 shrink-0 text-icon-soft-400" />
          <span className="text-ui text-text-strong-950">{t("chain.thisComputer")}</span>
        </li>
        {hops.map((id, i) => {
          const p = byId.get(id);
          const last = i === hops.length - 1;
          // The 2 px bar where the hop will land: above this row, or below the last.
          const edges = (
            <>
              {dropping && at === i && <span aria-hidden className="pointer-events-none absolute inset-x-0 -top-[1px] h-[2px] bg-primary-base" />}
              {dropping && last && at === hops.length && <span aria-hidden className="pointer-events-none absolute inset-x-0 -bottom-[1px] h-[2px] bg-primary-base" />}
            </>
          );
          if (!p) {
            return (
              <li key={`missing-${id}-${i}`} className="relative pl-[22px]">
                {edges}
                <div className="flex min-h-[36px] items-center gap-2 rounded-control border border-warning-base bg-warning-tint py-1 pl-2 pr-1">
                  <span className="w-[16px] shrink-0 text-center text-secondary tabular-nums text-text-soft-400">{i + 1}</span>
                  <AlertIcon aria-hidden className="size-3.5 shrink-0 text-warning-text" />
                  <span className="min-w-0 flex-1 truncate text-ui text-warning-text">{t("chainDialog.deletedHop")}</span>
                  <IconButton size="3xsmall" mode="ghost" variant="neutral" label={t("chainDialog.remove")} icon={<CloseIcon className="size-3.5" />} onClick={() => onChange(hops.filter((_, j) => j !== i))} />
                </div>
              </li>
            );
          }
          return (
            <li
              key={`${id}-${i}`}
              draggable
              className="relative pl-[22px]"
              onDragStart={(e) => {
                e.dataTransfer.effectAllowed = "move";
                e.dataTransfer.setData("text/plain", id);
                setDrag({ from: i, at: i });
              }}
              onDragOver={(e) => {
                if (!drag) return;
                e.preventDefault();
                const at = dropAt(e, i);
                setDrag((d) => (d && d.at !== at ? { ...d, at } : d));
              }}
              onDrop={(e) => { e.preventDefault(); finish(); }}
              onDragEnd={() => setDrag(null)}
            >
              {edges}
              <div className={cn(
                "flex min-h-[36px] items-center gap-2 rounded-control border border-stroke-soft-200 bg-bg-white-0 py-1 pl-2 pr-1",
                drag?.from === i && "opacity-50",
              )}>
                <span className="w-[16px] shrink-0 text-center text-secondary tabular-nums text-text-soft-400">{i + 1}</span>
                <DragHandleIcon aria-hidden className="size-3.5 shrink-0 cursor-grab text-icon-soft-400" />
                <ProxyFlag cc={p.country} height={14} />
                {/* Two lines, as Peek's route: the name keeps its room, the address goes under it. */}
                <div className="flex min-w-0 flex-1 flex-col">
                  <div className="flex min-w-0 items-center gap-1.5">
                    <span className="min-w-0 truncate text-ui text-text-strong-950">{proxyLabel(p)}</span>
                    <ProtocolPill kind={p.kind} />
                  </div>
                  <span className="min-w-0 truncate text-mono text-text-soft-400">{p.host}:{p.port}</span>
                </div>
                <div className="flex shrink-0 items-center">
                  <IconButton size="3xsmall" mode="ghost" variant="neutral" label={t("chainDialog.moveUp")} icon={<SortAscIcon className="size-3.5" />} disabled={i === 0} onClick={() => move(i, i - 1)} />
                  <IconButton size="3xsmall" mode="ghost" variant="neutral" label={t("chainDialog.moveDown")} icon={<SortDescIcon className="size-3.5" />} disabled={last} onClick={() => move(i, i + 1)} />
                  <IconButton size="3xsmall" mode="ghost" variant="neutral" label={t("chainDialog.remove")} icon={<CloseIcon className="size-3.5" />} onClick={() => onChange(hops.filter((_, j) => j !== i))} />
                </div>
              </div>
            </li>
          );
        })}
        <li className="flex h-[22px] items-center gap-2">
          <GlobeIcon aria-hidden className="size-3.5 shrink-0 text-icon-soft-400" />
          <span className="text-ui text-text-strong-950">{t("chain.website")}</span>
        </li>
      </ol>
    </div>
  );
}
