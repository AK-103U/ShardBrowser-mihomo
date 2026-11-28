import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Badge, Button, Modal, ProgressBar } from "@proxyshard/shardx-ui-kit";
import { DEFAULT_MAX_HOPS, HIGHEST_MAX_HOPS, MIN_MAX_HOPS, isNodeKind, mihomoLog, mihomoRemove, mihomoRestart, mihomoStart, mihomoStop, proxyLabel, proxyList, useMihomo, type ProxyEntry } from "../../../entities/proxy";
import type { Settings } from "../../../entities/settings";
import { toast } from "../../../shared/model/toast";
import { useT } from "../../../shared/i18n";
import { NumField } from "../../../shared/ui/NumField";
import { SelectField } from "../../../shared/ui/SelectField";
import { SettingRow, SettingsGroup, type SettingsProps } from "../SettingRow";

const MIHOMO_REPO_URL = "https://github.com/MetaCubeX/mihomo";
type LogLevel = NonNullable<Settings["mihomo_log_level"]>;
type ProcessMode = NonNullable<Settings["mihomo_process_mode"]>;

/// The Mihomo tab: the component on this computer, how its processes run, and
/// how subscriptions are read. Edits go to the draft; the Save bar keeps them.
export function MihomoSection({ s, setS }: SettingsProps) {
  const t = useT();
  const status = useMihomo((st) => st.status);
  const [proxies, setProxies] = useState<ProxyEntry[]>([]);
  const [logOpen, setLogOpen] = useState(false);
  const [log, setLog] = useState<string[]>([]);
  const [restarting, setRestarting] = useState(false);
  const [selected, setSelected] = useState("");
  const nodes = proxies.filter((p) => isNodeKind(p.kind) || p.kind === "chain");
  const nodeId = nodes.find((p) => p.id === selected)?.id ?? "";

  useEffect(() => { void proxyList().then(setProxies, () => setProxies([])); }, []);

  // The status is read again while the tab is open: every 500 ms while a
  // download runs, so its bar moves, and every 5 s otherwise.
  useEffect(() => {
    let alive = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const poll = async () => {
      const st = await useMihomo.getState().load();
      if (!alive) return;
      timer = setTimeout(poll, st?.downloading != null ? 500 : 5000);
    };
    void poll();
    return () => { alive = false; clearTimeout(timer); };
  }, []);

  const st = status;
  const download = () => {
    useMihomo.getState().download().catch((e) => toast.fail({ title: t("settings.mihomoDownloadFailed"), detail: e }));
  };
  const remove = async () => {
    try { await mihomoRemove(); }
    catch (e) { toast.fail({ title: t("settings.mihomoRemoveFailed"), detail: e }); }
    await useMihomo.getState().load();
  };
  const openLog = () => {
    setLogOpen(true);
    mihomoLog().then(setLog, (e) => toast.fail({ title: t("settings.mihomoLogFailed"), detail: e }));
  };
  const restart = async () => {
    setRestarting(true);
    try { await mihomoRestart(); toast.ok(t("settings.mihomoRestarted")); }
    catch (e) { toast.fail({ title: t("settings.mihomoRestartFailed"), detail: e }); }
    finally { setRestarting(false); await useMihomo.getState().load(); }
  };

  const mode: ProcessMode = s.mihomo_process_mode ?? "shared";
  const level: LogLevel = s.mihomo_log_level ?? "warning";
  const running = st?.processes ?? 0;
  const manual = st?.manual_running ?? (running > 0);
  const manualPort = st?.ports.some((p) => !p.profile_id);
  const nowHelp = !st || running === 0
    ? t("settings.mihomoNotRunning")
    : st.ports.length === 0 ? t("settings.mihomoStandby")
    : t("settings.mihomoRunningPorts", { count: running, ports: [...new Set(st.ports.map(({ port }) => `SOCKS5 127.0.0.1:${port}`))].join(", ") });
  const changeRun = async (stop: boolean) => {
    setRestarting(true);
    try { if (stop) await mihomoStop(); else await mihomoStart(nodeId || null); }
    catch (e) { toast.fail({ title: stop ? t("settings.mihomoStopFailed") : t("settings.mihomoStartFailed"), detail: e }); }
    finally { setRestarting(false); await useMihomo.getState().load(); }
  };

  // A deleted proxy still shows as chosen, so the help can say why nothing is checked.
  const via = s.sub_via ?? "";
  const viaGone = via !== "" && proxies.length > 0 && !proxies.some((p) => p.id === via);

  return (
    <div className="flex flex-col gap-[32px]">
      <SettingsGroup title={t("settings.mihomoGroupComponent")}>
        <SettingRow
          id="mihomo-component"
          title={t("settings.mihomoTitle")}
          help={t("settings.mihomoHelp")}
          control={st ? () => {
            // One control at a time: the bar while it downloads, then what is on disk.
            if (st.downloading != null) {
              return <div className="w-[160px]"><ProgressBar aria-label={t("settings.mihomoDownloadLabel")} value={st.downloading} showValue /></div>;
            }
            if (st.installed) {
              return (
                <div className="flex flex-wrap items-center justify-end gap-2">
                  <Badge color="success">{t("settings.mihomoInstalled", { version: st.version ?? "" })}</Badge>
                  {st.version !== st.latest && (
                    <Button variant="neutral" mode="stroke" size="xsmall" onClick={download}>
                      {t("settings.mihomoUpdate", { version: st.latest })}
                    </Button>
                  )}
                </div>
              );
            }
            return <Button variant="primary" mode="filled" size="xsmall" onClick={download}>{t("settings.mihomoDownload")}</Button>;
          } : undefined}
        />
        {st?.installed && (
          <SettingRow
            id="mihomo-location"
            title={t("settings.mihomoLocation")}
            help={<span className="text-mono break-all">{st.path}</span>}
            control={() => <Button variant="neutral" mode="stroke" size="xsmall" onClick={() => void remove()}>{t("settings.mihomoRemove")}</Button>}
          />
        )}
        <SettingRow
          id="mihomo-license"
          title={t("settings.mihomoLicense")}
          help={t("settings.mihomoLicenseHelp")}
          control={() => <Button variant="neutral" mode="ghost" size="xsmall" onClick={() => void openUrl(MIHOMO_REPO_URL).catch(() => {})}>{t("settings.mihomoViewSource")}</Button>}
        />
      </SettingsGroup>

      <SettingsGroup title={t("settings.mihomoGroupRun")}>
        <SettingRow
          id="mihomo-processes"
          title={t("settings.mihomoProcesses")}
          help={mode === "shared" ? t("settings.mihomoProcessesSharedHelp") : t("settings.mihomoProcessesPerProfileHelp")}
          control={({ labelId, helpId }) => (
            <div className="w-[240px]">
              <SelectField<ProcessMode>
                aria-labelledby={labelId}
                aria-describedby={helpId}
                value={mode}
                onChange={(v) => setS({ ...s, mihomo_process_mode: v })}
                options={[
                  { value: "shared", label: t("settings.mihomoProcessesShared") },
                  { value: "per_profile", label: t("settings.mihomoProcessesPerProfile") },
                ]}
              />
            </div>
          )}
        />
        <SettingRow
          id="mihomo-now"
          title={t("settings.mihomoNow")}
          help={nowHelp}
          control={() => (
            <div className="flex flex-wrap items-center justify-end gap-2">
              {st?.installed && !manualPort && nodes.length > 0 && (
                <div className="w-[240px]">
                  <SelectField aria-label={t("settings.mihomoNode")} value={nodeId} onChange={setSelected}
                    isSearchable options={[{ value: "", label: t("settings.mihomoNoExit") },
                      ...nodes.map((p) => ({ value: p.id, label: proxyLabel(p) }))]} />
                </div>
              )}
              {manual && !manualPort && nodeId && (
                <Button variant="primary" mode="filled" size="xsmall" disabled={restarting} onClick={() => void changeRun(false)}>{t("settings.mihomoEnableExit")}</Button>
              )}
              <Button variant="primary" mode="filled" size="xsmall" disabled={restarting || !st?.installed}
                onClick={() => void changeRun(manual)}>{manual ? t("settings.mihomoStop") : t("settings.mihomoStart")}</Button>
              <Button variant="neutral" mode="stroke" size="xsmall" onClick={openLog}>{t("settings.mihomoViewLog")}</Button>
              <Button
                variant="neutral"
                mode="stroke"
                size="xsmall"
                isLoading={restarting}
                disabled={!manual}
                onClick={() => void restart()}
              >
                {t("settings.mihomoRestart")}
              </Button>
            </div>
          )}
        />
        <SettingRow
          id="mihomo-dns"
          title={t("settings.mihomoDns")}
          help={t("settings.mihomoDnsHelp")}
          control={() => <Badge color="gray">{t("settings.mihomoFixed")}</Badge>}
        />
        <SettingRow
          id="mihomo-log-level"
          title={t("settings.mihomoLogLevel")}
          control={({ labelId }) => (
            <div className="w-[240px]">
              <SelectField<LogLevel>
                aria-labelledby={labelId}
                value={level}
                onChange={(v) => setS({ ...s, mihomo_log_level: v })}
                options={[
                  { value: "silent", label: t("settings.mihomoLevelSilent") },
                  { value: "error", label: t("settings.mihomoLevelError") },
                  { value: "warning", label: t("settings.mihomoLevelWarning") },
                  { value: "info", label: t("settings.mihomoLevelInfo") },
                  { value: "debug", label: t("settings.mihomoLevelDebug") },
                ]}
              />
            </div>
          )}
        />
      </SettingsGroup>

      {/* The hop limit a chain may have; a chain already longer keeps working (chainProblem). */}
      <SettingsGroup title={t("settings.mihomoGroupChains")}>
        <SettingRow
          id="mihomo-chain-max-hops"
          title={t("settings.chainMaxHops")}
          help={t("settings.chainMaxHopsHelp")}
          control={({ labelId, helpId }) => (
            <div className="w-[96px]">
              <NumField
                aria-labelledby={labelId}
                aria-describedby={helpId}
                value={s.chain_max_hops ?? DEFAULT_MAX_HOPS}
                min={MIN_MAX_HOPS}
                max={HIGHEST_MAX_HOPS}
                onChange={(v) => setS({ ...s, chain_max_hops: v })}
              />
            </div>
          )}
        />
      </SettingsGroup>

      <SettingsGroup title={t("settings.mihomoGroupSubs")}>
        <SettingRow
          id="mihomo-sub-interval"
          title={t("settings.mihomoSubInterval")}
          control={({ labelId }) => (
            <div className="w-[240px]">
              <SelectField<number>
                aria-labelledby={labelId}
                value={s.sub_interval_hours ?? 12}
                onChange={(v) => setS({ ...s, sub_interval_hours: v })}
                options={[
                  { value: 6, label: t("settings.mihomoEvery6h") },
                  { value: 12, label: t("settings.mihomoEvery12h") },
                  { value: 24, label: t("settings.mihomoDaily") },
                  { value: 0, label: t("settings.mihomoByHand") },
                ]}
              />
            </div>
          )}
        />
        <SettingRow
          id="mihomo-sub-via"
          title={t("settings.mihomoSubVia")}
          help={t("settings.mihomoSubViaHelp")}
          control={({ labelId, helpId }) => (
            <div className="w-[240px]">
              <SelectField
                aria-labelledby={labelId}
                aria-describedby={helpId}
                value={via}
                onChange={(v) => setS({ ...s, sub_via: v === "" ? null : v })}
                options={[
                  { value: "", label: t("settings.mihomoSubViaDirect") },
                  ...(viaGone ? [{ value: via, label: t("settings.storeProxyGone") }] : []),
                  ...proxies.map((p) => ({ value: p.id, label: proxyLabel(p) })),
                ]}
              />
            </div>
          )}
        />
      </SettingsGroup>

      <Modal open={logOpen} onOpenChange={setLogOpen} title={t("settings.mihomoLogTitle")} size="lg">
        {log.length === 0
          ? <p className="m-0 text-secondary text-text-sub-600">{t("settings.mihomoLogEmpty")}</p>
          : <pre className="mono m-0 max-h-[60vh] overflow-auto whitespace-pre-wrap break-all rounded-control bg-bg-weak-50 p-3 text-secondary text-text-strong-950">{log.join("\n")}</pre>}
      </Modal>
    </div>
  );
}
