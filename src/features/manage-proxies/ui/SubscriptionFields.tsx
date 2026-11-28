import { Checkbox, Input } from "@proxyshard/shardx-ui-kit";
import { SelectField, type SelectFieldOption } from "../../../shared/ui/SelectField";
import { useT } from "../../../shared/i18n";
import { kindShort, type ProxyEntry } from "../../../entities/proxy";

/// The Via select's "read it directly" choice. A proxy's id is never this.
export const DIRECT = "direct";

/// The form a subscription is read and saved with. `via` is a proxy id or DIRECT.
export type SubForm = {
  url: string;
  name: string;
  /** Hours between updates; 0 updates only by hand. */
  interval: number;
  via: string;
  autoAdd: boolean;
};

/// The link, name, update schedule, the proxy it is read through and the
/// add-new-nodes choice. The Add proxies link tab and Edit subscription share it.
export function SubscriptionFields({ value, onChange, proxies, urlError }: {
  value: SubForm;
  onChange: (patch: Partial<SubForm>) => void;
  proxies: readonly ProxyEntry[];
  urlError?: string;
}) {
  const t = useT();
  const intervals: SelectFieldOption<number>[] = [
    { value: 6, label: t("proxySub.every6h") },
    { value: 12, label: t("proxySub.every12h") },
    { value: 24, label: t("proxySub.daily") },
    { value: 0, label: t("proxySub.manual") },
  ];
  const vias: SelectFieldOption<string>[] = [
    { value: DIRECT, label: t("proxySub.viaDirect") },
    ...proxies.map((p) => ({
      value: p.id,
      label: p.name || `${p.host}:${p.port}`,
      hint: kindShort(p.kind),
    })),
  ];
  return (
    <div className="flex flex-col gap-3">
      <Input
        label={t("proxySub.link")}
        inputSize="xsmall"
        wrapperClassName="gap-[6px]"
        className="mono"
        required
        technical
        placeholder={t("proxySub.linkPlaceholder")}
        value={value.url}
        error={urlError}
        onChange={(e) => onChange({ url: e.target.value })}
      />
      <Input
        label={t("proxySub.name")}
        inputSize="xsmall"
        wrapperClassName="gap-[6px]"
        placeholder={t("proxySub.namePlaceholder")}
        value={value.name}
        onChange={(e) => onChange({ name: e.target.value })}
      />
      <SelectField
        label={t("proxySub.interval")}
        value={value.interval}
        options={intervals}
        onChange={(interval) => onChange({ interval })}
      />
      <div className="flex flex-col gap-1.5">
        <SelectField
          label={t("proxySub.via")}
          value={value.via}
          options={vias}
          isSearchable={vias.length > 8}
          onChange={(via) => onChange({ via })}
        />
        <p className="m-0 text-secondary text-text-soft-400">{t("proxySub.viaHelp")}</p>
      </div>
      <div className="flex flex-col gap-1.5">
        <Checkbox
          label={t("proxySub.autoAdd")}
          checked={value.autoAdd}
          onChange={(e) => onChange({ autoAdd: e.target.checked })}
        />
        <p className="m-0 text-secondary text-text-soft-400">{t("proxySub.autoAddHelp")}</p>
      </div>
    </div>
  );
}
