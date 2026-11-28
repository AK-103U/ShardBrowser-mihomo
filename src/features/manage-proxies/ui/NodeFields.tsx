import { useState } from "react";
import { IconButton, Input } from "@proxyshard/shardx-ui-kit";
import { EyeIcon, EyeOffIcon } from "../../../shared/icons";
import { SelectField } from "../../../shared/ui/SelectField";
import { useT } from "../../../shared/i18n";
import { isYamlNodeKind, privateNodeParam, type NodeKind, type ShareNodeKind } from "../../../entities/proxy";

type Params = Record<string, string>;
/** An option label: a translation key (`i18n`), or a protocol's own word that is never translated. */
type Opt = { value: string; label: string; i18n?: true };

/// One protocol setting. `when` shows it only in some states of the others
/// (Reality's key only under Reality); `required` is the Save gate's check
/// for those shown. Labels are translation keys.
type Spec = {
  key: string;
  label: string;
  literal?: boolean;
  required?: boolean;
  secret?: boolean;
  mono?: boolean;
  full?: boolean;
  when?: (p: Params) => boolean;
  options?: Opt[];
};

const none: Opt = { value: "", label: "editNode.none", i18n: true };
const NET_LABEL: Record<string, string> = { tcp: "TCP", ws: "WebSocket", http: "HTTP", h2: "HTTP/2", grpc: "gRPC", xhttp: "XHTTP" };
/// The transports Mihomo runs for a protocol (XHTTP is VLESS only).
const net = (...values: string[]): Opt[] => values.map((value) => ({ value, label: NET_LABEL[value] }));
const FP: Opt[] = ["chrome", "firefox", "safari", "edge", "ios", "random"].map((v) => ({ value: v, label: v }));
const TLS: Opt = { value: "tls", label: "editNode.tls", i18n: true };
const PASSWORD = "proxyEditor.passwordLabel";
const isWs = (p: Params) => p.network === "ws";
const isGrpc = (p: Params) => p.network === "grpc";
const WS_GRPC: Spec[] = [
  { key: "path", label: "editNode.path", mono: true, when: isWs },
  { key: "ws_host", label: "editNode.wsHost", mono: true, when: isWs },
  { key: "grpc_service", label: "editNode.grpcService", mono: true, when: isGrpc },
];
const hasTls = (p: Params) => !!p.security && p.security !== "none";
const CERT: Spec = { key: "skip_cert", label: "editNode.skipCert", options: [
  { value: "false", label: "editNode.skipCertVerify", i18n: true },
  { value: "true", label: "editNode.skipCertSkip", i18n: true },
] };

const SPECS: Record<ShareNodeKind, Spec[]> = {
  vless: [
    { key: "uuid", label: "editNode.uuid", required: true, secret: true, mono: true },
    { key: "flow", label: "editNode.flow", options: [none, { value: "xtls-rprx-vision", label: "xtls-rprx-vision" }] },
    { key: "network", label: "editNode.network", options: net("tcp", "ws", "http", "h2", "grpc", "xhttp") },
    { key: "security", label: "editNode.security", options: [none, TLS, { value: "reality", label: "editNode.reality", i18n: true }] },
    { key: "sni", label: "editNode.sni", mono: true, when: hasTls },
    { key: "fp", label: "editNode.fp", options: FP, when: hasTls },
    { key: "pbk", label: "editNode.pbk", required: true, mono: true, full: true, when: (p) => p.security === "reality" },
    { key: "sid", label: "editNode.sid", mono: true, when: (p) => p.security === "reality" },
    ...WS_GRPC,
  ],
  vmess: [
    { key: "uuid", label: "editNode.uuid", required: true, secret: true, mono: true },
    { key: "alter_id", label: "editNode.alterId", mono: true },
    { key: "cipher", label: "editNode.cipher", options: ["auto", "aes-128-gcm", "chacha20-poly1305", "none"].map((v) => ({ value: v, label: v })) },
    { key: "network", label: "editNode.network", options: net("tcp", "ws", "http", "h2", "grpc") },
    { key: "security", label: "editNode.security", options: [none, TLS] },
    { key: "sni", label: "editNode.sni", mono: true, when: (p) => p.security === "tls" },
    ...WS_GRPC,
  ],
  trojan: [
    { key: "password", label: PASSWORD, required: true, secret: true, mono: true },
    { key: "network", label: "editNode.network", options: net("tcp", "ws", "grpc") },
    ...WS_GRPC,
    { key: "sni", label: "editNode.sni", mono: true },
    { key: "fp", label: "editNode.fp", options: FP },
    CERT,
  ],
  ss: [
    { key: "cipher", label: "editNode.cipher", options: ["2022-blake3-aes-128-gcm", "2022-blake3-aes-256-gcm", "aes-128-gcm", "aes-256-gcm", "chacha20-ietf-poly1305"].map((v) => ({ value: v, label: v })) },
    { key: "password", label: PASSWORD, required: true, secret: true, mono: true },
  ],
  hysteria2: [
    { key: "password", label: PASSWORD, required: true, secret: true, mono: true },
    { key: "sni", label: "editNode.sni", mono: true },
    { key: "obfs", label: "editNode.obfs", options: [none, { value: "salamander", label: "salamander" }] },
    { key: "obfs_password", label: "editNode.obfsPassword", required: true, secret: true, mono: true, when: (p) => p.obfs === "salamander" },
    { key: "up", label: "editNode.up", mono: true },
    { key: "down", label: "editNode.down", mono: true },
    { key: "ports", label: "editNode.ports", mono: true },
    CERT,
  ],
  anytls: [
    { key: "password", label: PASSWORD, required: true, secret: true, mono: true },
    { key: "sni", label: "editNode.sni", mono: true },
    { key: "alpn", label: "editNode.alpn", mono: true },
    CERT,
    { key: "idle_session_check_interval", label: "editNode.idleCheck", mono: true },
    { key: "idle_session_timeout", label: "editNode.idleTimeout", mono: true },
    { key: "min_idle_session", label: "editNode.minIdle", mono: true },
  ],
  tuic: [
    { key: "uuid", label: "editNode.uuid", required: true, secret: true, mono: true },
    { key: "password", label: PASSWORD, required: true, secret: true, mono: true },
    { key: "congestion", label: "editNode.congestion", options: ["bbr", "cubic", "new_reno"].map((v) => ({ value: v, label: v })) },
    { key: "alpn", label: "editNode.alpn", mono: true },
    { key: "sni", label: "editNode.sni", mono: true },
  ],
};

/// The first required setting of `kind` that is shown and empty, as its
/// translation key; null when all are filled. The dialog's Save waits for it.
export function missingNodeField(kind: NodeKind, params: Params): string | null {
  if (isYamlNodeKind(kind)) return null;
  for (const s of SPECS[kind]) {
    if (s.required && (!s.when || s.when(params)) && !(params[s.key] ?? "").trim()) return s.label;
  }
  return null;
}

/// Where each imported option this form has no field for sits ("ws-opts.headers.User-Agent").
const keptPaths = (v: Record<string, unknown>, pre = ""): string[] =>
  Object.entries(v).flatMap(([k, x]) => x && typeof x === "object" && !Array.isArray(x) && Object.keys(x).length > 0
    ? keptPaths(x as Record<string, unknown>, `${pre}${k}.`)
    : [`${pre}${k}`]);

/// The protocol settings of a Mihomo node, in a two-column grid. Secrets get
/// an eye; a disabled set (a subscription's node) is read-only. `extra` is
/// what an import had beyond these fields: named here, kept as it was, its
/// values only in the Mihomo config (which masks secrets).
export function NodeFields({ kind, params, extra, onChange, disabled = false }: {
  kind: NodeKind;
  params: Params;
  extra?: Record<string, unknown>;
  onChange: (params: Params) => void;
  disabled?: boolean;
}) {
  const t = useT();
  const kept = extra ? keptPaths(extra) : [];
  const shown: Spec[] = isYamlNodeKind(kind)
    ? Object.keys(params).map((key) => ({ key, label: key, literal: true, secret: privateNodeParam(key), mono: true }))
    : SPECS[kind].filter((s) => !s.when || s.when(params));
  return (
    <div className="flex flex-col gap-4">
      <div className="grid grid-cols-2 gap-stack-md">
        {shown.map((s) => (
          // Keyed by kind, so a switch of kind starts each eye hidden again.
          <div key={`${kind}.${s.key}`} className={s.full ? "col-span-2" : undefined}>
            <ParamField
              spec={s}
              value={params[s.key] ?? (s.key === "skip_cert" ? "false" : "")}
              disabled={disabled}
              onChange={(v) => onChange({ ...params, [s.key]: v })}
            />
          </div>
        ))}
      </div>
      {params.skip_cert === "true" && (
        <p className="m-0 -mt-2 text-secondary text-error-text">{t("editNode.skipCertWarn")}</p>
      )}
      {kept.length > 0 && (
        <div className="flex flex-col gap-1">
          <p className="m-0 text-secondary text-text-sub-600">{t("editNode.kept")}</p>
          <p className="m-0 break-all text-mono text-text-strong-950">{kept.join(", ")}</p>
          <p className="m-0 text-secondary text-text-soft-400">{t("editNode.keptHelp")}</p>
        </div>
      )}
    </div>
  );
}

function ParamField({ spec, value, onChange, disabled }: { spec: Spec; value: string; onChange: (v: string) => void; disabled: boolean }) {
  const t = useT();
  const [shownSecret, setShownSecret] = useState(false);
  const field = spec.literal ? spec.label : t(spec.label);
  const label = `${field}${spec.required ? " *" : ""}`;
  // A select: the options' words are translated only where they are keys.
  if (spec.options) {
    // An imported value this list lacks (a fingerprint like "360") stays shown and kept.
    const options = !value || spec.options.some((o) => o.value === value) ? spec.options : [...spec.options, { value, label: value }];
    return (
      <SelectField
        label={label}
        value={value}
        disabled={disabled}
        onChange={onChange}
        options={options.map((o) => ({ value: o.value, label: o.i18n ? t(o.label) : o.label }))}
      />
    );
  }
  return (
    <Input
      label={label}
      inputSize="xsmall"
      wrapperClassName="gap-[6px]"
      className={spec.mono ? "mono" : undefined}
      // Same eye as the password: one name, `aria-pressed` for whether it shows (PC-073).
      {...(spec.secret ? { secret: true, type: shownSecret ? "text" : "password", rightIcon: (
        <IconButton
          size="3xsmall"
          className="focus-ring-inset"
          label={t("editNode.showField", { field })}
          aria-pressed={shownSecret}
          icon={shownSecret ? <EyeOffIcon className="size-3.5" /> : <EyeIcon className="size-3.5" />}
          onClick={() => setShownSecret((v) => !v)}
        />
      ) } : {})}
      disabled={disabled}
      value={value}
      onChange={(e) => onChange(e.target.value)}
    />
  );
}
