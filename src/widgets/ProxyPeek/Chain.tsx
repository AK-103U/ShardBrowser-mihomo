import { useEffect, useMemo, type ReactNode } from "react";
import { Alert, Button, ProgressBar } from "@proxyshard/shardx-ui-kit";
import { AlertIcon, ComputerIcon, DownloadIcon, EditIcon, GlobeIcon, SpinnerIcon } from "../../shared/icons";
import { CountryFlag } from "../../shared/ui/CountryFlag";
import { ProtocolPill } from "../../shared/ui/ProtocolPill";
import { explainError } from "../../shared/lib/errors";
import { useT } from "../../shared/i18n";
import { chainOf, proxiesById, useChainEditor, useMihomo, useProxy, type ChainHop, type ProxyEntry } from "../../entities/proxy";

/// The route of a chain: this computer, each hop in turn, then the website.
/// Each stop shows how long the round trip to it took in the last test (the
/// test runs hop by hop, so the exit's result is the whole route's). A hop
/// opens in Peek; a hop that was deleted is a warning stop.
export function Chain({ proxy: p }: { proxy: ProxyEntry }) {
  const t = useT();
  const proxies = useProxy((s) => s.proxies);
  const snap = useProxy((s) => s.snapshots[p.id]);
  const busy = useProxy((s) => !!s.proxyTesting[p.id]);
  const links = useMemo(() => chainOf(p, proxiesById(proxies)), [p, proxies]);
  const hopOf = (id: string): ChainHop | undefined => snap?.hops?.find((h) => h.id === id);
  const openPeek = (id: string) => useProxy.getState().openPeek(id);

  const spinner = <SpinnerIcon className="size-3.5 animate-spin text-icon-soft-400" />;
  const notTested = <span className="text-text-soft-400">{t("chain.notTested")}</span>;

  return (
    <>
      <ol className="m-0 flex list-none flex-col p-0" aria-label={t("proxyPeek.chain")}>
        <Stop marker={<ComputerIcon className="size-3.5 text-icon-soft-400" />} title={<span className="text-ui text-text-strong-950">{t("chain.thisComputer")}</span>} />
        {links.map((link, i) =>
          link.missing ? (
            <Stop
              key={`missing-${i}-${link.id}`}
              marker={<AlertIcon className="size-3.5 text-warning-text" />}
              title={<span className="text-ui text-warning-text">{t("chain.hopDeleted")}</span>}
            />
          ) : (
            <HopStop
              key={`${i}-${link.proxy.id}`}
              hop={link.proxy}
              result={hopOf(link.proxy.id)}
              busy={busy}
              onOpen={openPeek}
            />
          ),
        )}
        <Stop
          last
          marker={<GlobeIcon className="size-3.5 text-icon-soft-400" />}
          title={<span className="text-ui text-text-strong-950">{t("chain.website")}</span>}
          right={
            snap?.ip ? (
              <>
                <span className="mono text-secondary text-text-sub-600">{snap.ip}</span>
                {snap.country_code && <CountryFlag cc={snap.country_code} height={14} />}
              </>
            ) : busy ? spinner : notTested
          }
        />
      </ol>
      <p className="m-0 text-secondary text-text-soft-400">{t("chain.help")}</p>
      <div>
        <Button
          variant="neutral" mode="stroke" size="3xsmall" leftIcon={<EditIcon className="size-3.5" />}
          onClick={() => useChainEditor.getState().openEdit(p.id)}
        >
          {t("chain.edit")}
        </Button>
      </div>
    </>
  );
}

/// The Mihomo component's download, offered when a node or a chain needs it
/// and it is not here yet. Nothing when it is installed.
export function MihomoAlert() {
  const t = useT();
  const status = useMihomo((s) => s.status);
  const downloading = status?.downloading != null;
  // Polls the component's download while it runs, so the bar moves.
  useEffect(() => {
    if (!downloading) return;
    const id = window.setInterval(() => void useMihomo.getState().load(), 500);
    return () => window.clearInterval(id);
  }, [downloading]);
  if (!status || status.installed) return null;
  return (
    <div className="px-inset py-[20px]">
      <Alert
        status="information"
        action={
          <Button
            variant="neutral" mode="stroke" size="3xsmall" leftIcon={<DownloadIcon className="size-3.5" />}
            isLoading={downloading} onClick={() => void useMihomo.getState().download()}
          >
            {t("chain.download")}
          </Button>
        }
      >
        <span>{t("chain.mihomoMissing")}</span>
        {downloading && (
          <ProgressBar className="mt-2" value={status.downloading ?? 0} showValue aria-label={t("chain.downloading")} />
        )}
      </Alert>
    </div>
  );
}

/// One hop of the route: its name (a link that opens it in Peek) and its
/// protocol on the first line, its address under it, and its round trip
/// from the last test on the right.
function HopStop({ hop, result, busy, onOpen }: {
  hop: ProxyEntry;
  result: ChainHop | undefined;
  busy: boolean;
  onOpen: (id: string) => void;
}) {
  const t = useT();
  const name = hop.name || `${hop.host}:${hop.port}`;
  let right: ReactNode;
  if (result?.ms != null) right = <span className="mono text-secondary tabular-nums text-text-sub-600">{t("proxyPeek.ms", { ms: result.ms })}</span>;
  else if (result?.error) right = <span className="text-secondary text-error-text">{t("proxyTestResult.failed")}</span>;
  else if (busy) right = <SpinnerIcon className="size-3.5 animate-spin text-icon-soft-400" />;
  else right = <span className="text-secondary text-text-soft-400">{t("chain.notTested")}</span>;
  return (
    <Stop
      marker={<span className="size-[7px] rounded-full bg-text-soft-400" />}
      title={
        <>
          <Button variant="neutral" mode="link" size="3xsmall" className="min-w-0 text-ui text-text-strong-950" onClick={() => onOpen(hop.id)}>
            {name}
          </Button>
          <ProtocolPill kind={hop.kind} />
        </>
      }
      sub={
        <>
          <span className="min-w-0 truncate text-mono text-text-soft-400">{hop.host}:{hop.port}</span>
          {result?.error && <span className="sr-only">{explainError(result.error) ?? result.error}</span>}
        </>
      }
      detail={result?.error ? <span className="text-secondary text-error-text">{explainError(result.error) ?? result.error}</span> : undefined}
      right={right}
    />
  );
}

/// One stop of the route: a 14 px marker column with the line down to the
/// next stop, what the stop is (a title line, an optional second line and a
/// reason under them), and its result on the right of the title line.
function Stop({ marker, title, sub, detail, right, last }: {
  marker: ReactNode;
  title: ReactNode;
  sub?: ReactNode;
  detail?: ReactNode;
  right?: ReactNode;
  last?: boolean;
}) {
  return (
    <li className="relative grid grid-cols-[14px_minmax(0,1fr)_auto] gap-x-2.5 pb-3.5 last:pb-0">
      <span className="flex h-[20px] items-center justify-center">{marker}</span>
      {/* From under this marker to the top of the next one. */}
      {!last && <span aria-hidden="true" className="absolute left-[7px] top-[17px] -bottom-[3px] w-px bg-stroke-sub-300" />}
      <div className="flex min-w-0 flex-col gap-0.5">
        <div className="flex min-h-[20px] min-w-0 items-center gap-1.5">{title}</div>
        {sub && <div className="flex min-w-0 items-center gap-1.5">{sub}</div>}
        {detail}
      </div>
      {right && <div className="flex h-[20px] items-center gap-1.5">{right}</div>}
    </li>
  );
}
