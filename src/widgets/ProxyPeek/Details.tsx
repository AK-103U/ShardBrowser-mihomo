import { useEffect, useMemo, useState } from "react";
import { IconButton } from "@proxyshard/shardx-ui-kit";
import { AlertIcon, EyeIcon, EyeOffIcon } from "../../shared/icons";
import { CountryFlag } from "../../shared/ui/CountryFlag";
import { SelectField } from "../../shared/ui/SelectField";
import { PropertyButton, PropertyRow, PropertySheet, PropertyValue } from "../../shared/ui/peek";
import { toast } from "../../shared/model/toast";
import { useT } from "../../shared/i18n";
import { chainOf, exitOf, isChain, isNodeKind, kindName, proxiesById, useMihomo, useProxy, useSubscriptions, viaMihomo, type ProxyEntry } from "../../entities/proxy";
import { useInTeam } from "../../entities/space";
import { isYamlNodeKind, privateNodeParam } from "../../entities/proxy";
import { PS_SIGNATURES, psActive, psSignatureSet } from "../../entities/proxyshard";

type T = ReturnType<typeof useT>;

/// A proxy's details, read: label and value rows, as the profile panel's.
/// Nothing here changes the proxy; Edit in the header opens the dialog where
/// it is changed and saved by hand (a chain's, the chain editor). A secret (a
/// password, a UUID) is dots until its own eye shows it (and then it is on the
/// screen, not just in the page).
export function Details({ proxy: p }: { proxy: ProxyEntry }) {
  const t = useT();
  const none = t("proxyPeek.none");
  const node = isNodeKind(p.kind);
  const chain = isChain(p);
  const proxies = useProxy((s) => s.proxies);
  const profiles = useProxy((s) => s.profiles);
  const subs = useSubscriptions((s) => s.subs);
  const mihomo = useMihomo((s) => s.status);
  const inTeam = useInTeam();
  // The Runs row reads the port Mihomo gives this proxy; the subscription row reads the name.
  useEffect(() => {
    void useMihomo.getState().load();
    void useSubscriptions.getState().load();
  }, []);

  const byId = useMemo(() => proxiesById(proxies), [proxies]);
  const links = useMemo(() => (chain ? chainOf(p, byId) : []), [chain, p, byId]);
  const exit = chain ? exitOf(p, byId) : undefined;
  const hops = p.hops ?? [];
  // The hops a member cannot run: node hops (the ones Mihomo carries) without shared credentials.
  const unshared = links.filter((l) => l.proxy && viaMihomo(l.proxy) && !l.proxy.share_credentials).length;
  const sub = p.subscription ? subs.find((s) => s.id === p.subscription) : undefined;
  const port = viaMihomo(p)
    ? mihomo?.ports.find((x) => profiles.some((pr) => pr.id === x.profile_id && pr.proxy_id === p.id))
    : undefined;

  return (
    <PropertySheet>
      {/* 2 px between 32 px rows, as the profile panel's. */}
      <div className="flex flex-col gap-[2px]">
        {chain ? (
          <>
            <TextRow id="type" label={t("proxyEditor.typeLabel")} value={t("proxyChain.kind")} />
            <TextRow id="hops" label={t("proxyPeek.hopsLabel")} value={hops.length === 1 ? t("proxyPeek.hopsOne") : t("proxyPeek.hops", { n: hops.length })} />
            <ExitRow exit={exit} deleted={hops.length > 0 && !exit} />
          </>
        ) : (
          <>
            <TextRow id="type" label={t("proxyEditor.typeLabel")} value={kindName(p.kind)} />
            <TextRow id="host" label={t("proxyEditor.hostLabel")} value={p.host} mono selectable />
            <TextRow id="port" label={t("proxyEditor.portLabel")} value={String(p.port)} mono selectable />
          </>
        )}
        {!chain && node && <NodeRows proxy={p} />}
        {!chain && !node && (
          <>
            <TextRow id="username" label={t("proxyEditor.usernameLabel")} value={p.username || none} empty={!p.username} selectable={!!p.username} />
            <Secret id="password" label={t("proxyEditor.passwordLabel")} value={p.password} showLabel={t("proxyPeek.showPassword")} />
          </>
        )}
        {!chain && (
          <PropertyRow id="country" label={t("proxyEditor.countryLabel")}>
            {() => (
              <PropertyValue empty={!p.country}>
                {p.country ? (
                  <>
                    <CountryFlag cc={p.country} height={14} />
                    <span className="truncate">{p.country}</span>
                  </>
                ) : <span className="truncate">{none}</span>}
              </PropertyValue>
            )}
          </PropertyRow>
        )}
        {/* A chain is always made here; where its hops came from is in theirs. */}
        {!chain && (
          <TextRow
            id="source"
            label={t("proxyPeek.source")}
            value={p.subscription ? (sub ? t("proxyPeek.sourceSubscription", { name: sub.name }) : t("proxyPeek.sourceSubscriptionNoName")) : t("proxyPeek.sourceManual")}
          />
        )}
        {viaMihomo(p) && (
          <TextRow
            id="runs"
            label={t("proxyPeek.runs")}
            value={port ? t("proxyPeek.runsMihomoPort", { addr: `127.0.0.1:${port.port}` }) : t("proxyPeek.runsMihomo")}
            selectable={!!port}
          />
        )}
        {inTeam && chain && (
          <TextRow
            id="team"
            label={t("proxyPeek.team")}
            value={
              unshared === 0 ? t("proxyPeek.teamChainShared")
                : unshared === 1 ? t("proxyPeek.teamChainNotSharedOne")
                  : t("proxyPeek.teamChainNotShared", { n: unshared })
            }
            wrap
          />
        )}
        {inTeam && !chain && viaMihomo(p) && (
          <TextRow id="team" label={t("proxyPeek.team")} value={p.share_credentials ? t("proxyPeek.teamShared") : t("proxyPeek.teamNotShared")} wrap />
        )}
        <TextRow id="notes" label={t("proxyPeek.notes")} value={p.notes || t("peek.noNotes")} empty={!p.notes} wrap selectable={!!p.notes} />
      </div>
      {!chain && <Signature proxy={p} />}
    </PropertySheet>
  );
}

/// One text fact of the proxy, read: its label, and its value on one line (or more, `wrap`).
function TextRow({ id, label, value, empty, wrap, mono, selectable }: {
  id: string;
  label: string;
  value: string;
  empty?: boolean;
  wrap?: boolean;
  mono?: boolean;
  selectable?: boolean;
}) {
  return (
    <PropertyRow id={id} label={label}>
      {() => (
        <PropertyValue empty={empty} wrap={wrap}>
          <span
            {...(selectable ? { "data-selectable": "" } : {})}
            className={mono ? "mono min-w-0 truncate" : wrap ? "min-w-0 whitespace-pre-wrap break-words" : "min-w-0 truncate"}
          >
            {value}
          </span>
        </PropertyValue>
      )}
    </PropertyRow>
  );
}

/// A secret read: dots until its own eye shows it. Each secret has its own eye,
/// so showing a UUID does not show the password beside it.
function Secret({ id, label, value, showLabel }: { id: string; label: string; value: string; showLabel: string }) {
  const t = useT();
  const [shown, setShown] = useState(false);
  return (
    <PropertyRow id={id} label={label}>
      {() => (
        <>
          <PropertyValue empty={!value}>
            {!value ? <span className="truncate">{t("proxyPeek.none")}</span>
              : shown ? <span data-selectable className="mono min-w-0 truncate">{value}</span>
              : <span aria-hidden="true" className="min-w-0 truncate">••••••••</span>}
          </PropertyValue>
          {value && (
            // One name per secret; whether it is shown is `aria-pressed` (PC-073).
            <IconButton
              size="3xsmall"
              label={showLabel}
              aria-pressed={shown}
              icon={shown ? <EyeOffIcon className="size-3.5" /> : <EyeIcon className="size-3.5" />}
              onClick={() => setShown((v) => !v)}
            />
          )}
        </>
      )}
    </PropertyRow>
  );
}

/// The protocol rows a Mihomo node has, in place of Username and Password.
function NodeRows({ proxy: p }: { proxy: ProxyEntry }) {
  const t = useT();
  const none = t("proxyPeek.none");
  const v = p.params ?? {};
  const sni = <TextRow id="sni" label={t("proxyPeek.sni")} value={v.sni || none} empty={!v.sni} mono selectable={!!v.sni} />;
  const uuid = <Secret id="uuid" label={t("proxyPeek.uuid")} value={v.uuid ?? ""} showLabel={t("proxyPeek.showUuid")} />;
  const password = <Secret id="password" label={t("proxyEditor.passwordLabel")} value={v.password ?? ""} showLabel={t("proxyPeek.showPassword")} />;
  const transport = <TextRow id="transport" label={t("proxyPeek.transport")} value={transportOf(p, t)} />;
  const opt = (key: string, label: string) => v[key] ? <TextRow id={key} label={t(label)} value={v[key]} mono selectable /> : null;
  const cert = <TextRow id="skip_cert" label={t("editNode.skipCert")} value={t(v.skip_cert === "true" ? "editNode.skipCertSkip" : "editNode.skipCertVerify")} />;
  switch (p.kind) {
    case "vless":
      return <>{uuid}{transport}{sni}{v.flow ? <TextRow id="flow" label={t("proxyPeek.flow")} value={v.flow} mono selectable /> : null}</>;
    case "vmess":
      return <>{uuid}{transport}{sni}</>;
    case "trojan":
      return <>{password}{transport}{sni}</>;
    case "ss":
      return (
        <>
          <TextRow id="cipher" label={t("proxyPeek.cipher")} value={v.cipher || none} empty={!v.cipher} mono selectable={!!v.cipher} />
          {password}
        </>
      );
    case "hysteria2":
      return (
        <>
          {password}
          {sni}
          <TextRow id="obfs" label={t("proxyPeek.obfs")} value={v.obfs || none} empty={!v.obfs} mono selectable={!!v.obfs} />
          {opt("ports", "editNode.ports")}{opt("up", "editNode.up")}{opt("down", "editNode.down")}{cert}
        </>
      );
    case "anytls":
      return <>{password}{sni}{opt("alpn", "editNode.alpn")}{cert}{opt("idle_session_check_interval", "editNode.idleCheck")}{opt("idle_session_timeout", "editNode.idleTimeout")}{opt("min_idle_session", "editNode.minIdle")}</>;
    case "tuic":
      return (
        <>
          {uuid}
          {password}
          <TextRow id="congestion" label={t("proxyPeek.congestion")} value={v.congestion || none} empty={!v.congestion} mono selectable={!!v.congestion} />
        </>
      );
    default:
      if (isYamlNodeKind(p.kind)) return <>{Object.entries(v).map(([k, value]) => privateNodeParam(k)
        ? <Secret key={k} id={k} label={k} value={value} showLabel={t("editNode.showField", { field: k })} />
        : <TextRow key={k} id={k} label={k} value={value} mono selectable />
      )}</>;
      return null;
  }
}

const NETWORK: Record<string, string> = { tcp: "TCP", ws: "WebSocket", grpc: "gRPC", h2: "HTTP/2", http: "HTTP/2" };
const SECURITY: Record<string, string> = { tls: "TLS", reality: "Reality" };

/// A node's transport as one line: the network (a WebSocket with its path),
/// then the security layer when it has one ("TCP, Reality"). Trojan is always TLS.
function transportOf(p: ProxyEntry, t: T): string {
  const v = p.params ?? {};
  const net = v.network || "tcp";
  const netName = NETWORK[net] ?? net.toUpperCase();
  const network = net === "ws" && v.path ? `${netName} ${v.path}` : netName;
  const sec = v.security ?? (p.kind === "trojan" ? "tls" : "");
  const security = SECURITY[sec] ?? (sec && sec !== "none" ? sec.toUpperCase() : "");
  return security ? t("proxyPeek.transportBoth", { network, security }) : network;
}

/// A chain's exit, the proxy websites see, as a button that opens it in Peek,
/// with its flag. Deleted, it is a warning: the chain cannot run until its last hop is picked again.
function ExitRow({ exit, deleted }: { exit: ProxyEntry | undefined; deleted: boolean }) {
  const t = useT();
  const none = t("proxyPeek.none");
  return (
    <PropertyRow id="exit" label={t("proxyPeek.exit")}>
      {(labelId) => {
        if (deleted) {
          return (
            <PropertyValue wrap className="text-warning-text">
              <AlertIcon className="mt-0.5 size-3.5 shrink-0" />
              <span className="min-w-0 whitespace-pre-wrap break-words">{t("proxyPeek.exitDeleted")}</span>
            </PropertyValue>
          );
        }
        if (!exit) return <PropertyValue empty><span className="truncate">{none}</span></PropertyValue>;
        return (
          <PropertyButton labelledBy={labelId} onClick={() => useProxy.getState().openPeek(exit.id)}>
            {exit.country && <CountryFlag cc={exit.country} height={14} />}
            <span className="truncate">{exit.name || `${exit.host}:${exit.port}`}</span>
          </PropertyButton>
        );
      }}
    </PropertyRow>
  );
}

/// A proxy from a ProxyShard DC/ISP order (its notes carry the order id) can
/// change the p0f OS signature of its IP. It applies at once, as a command
/// does: it changes the order at ProxyShard, not this proxy's saved fields.
function Signature({ proxy }: { proxy: ProxyEntry }) {
  const t = useT();
  const orderId = useMemo(() => {
    const m = proxy.notes.match(/ProxyShard (?:order|订单) (\d+)/);
    return m ? Number(m[1]) : null;
  }, [proxy.notes]);
  const [current, setCurrent] = useState("");
  useEffect(() => {
    if (!orderId) return;
    let alive = true;
    psActive(orderId)
      .then((r) => { if (alive) setCurrent((r.data ?? []).find((d: { ip: string }) => d.ip === proxy.host)?.signature ?? ""); })
      .catch(() => {});
    return () => { alive = false; };
  }, [orderId, proxy.host]);
  if (!orderId) return null;
  return (
    <div className="mt-stack-md">
      <SelectField
        label={t("proxyEditor.signatureLabel", { n: orderId })}
        value={current}
        placeholder={t("proxyEditor.signatureKeep")}
        options={PS_SIGNATURES}
        onChange={(sig) => {
          if (!sig || sig === current) return;
          psSignatureSet(orderId, [{ ip: proxy.host, signature: sig }])
            .then(() => { setCurrent(sig); toast.ok(t("proxyEditor.p0fSet", { sig })); })
            .catch((e) => toast.fail({ title: t("proxyEditor.p0fFailed"), detail: e }));
        }}
      />
    </div>
  );
}
