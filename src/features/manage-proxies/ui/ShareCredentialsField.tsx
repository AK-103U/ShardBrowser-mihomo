import { useState } from "react";
import { Alert, AlertModal, Checkbox, Switch } from "@proxyshard/shardx-ui-kit";
import { useT } from "../../../shared/i18n";

/// Whether a team's node hands its credentials to members' computers. Off by
/// default. Turning it on asks first, with the risks, and the team must tick
/// that it understands them. Turning it off needs no words.
export function ShareCredentialsField({ name, shared, onChange }: {
  name: string;
  shared: boolean;
  onChange: (shared: boolean) => void;
}) {
  const t = useT();
  const [asking, setAsking] = useState(false);
  const [understood, setUnderstood] = useState(false);

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-col gap-2">
        <Switch
          label={t("editNode.shareSwitch")}
          checked={shared}
          onChange={(on) => {
            if (!on) { onChange(false); return; }
            setUnderstood(false);
            setAsking(true);
          }}
        />
        <p className="m-0 text-secondary text-text-soft-400">{t("editNode.shareHelp")}</p>
      </div>
      {shared && <Alert status="warning">{t("editNode.shareOn")}</Alert>}
      <AlertModal
        open={asking}
        onOpenChange={(o) => { if (!o) setAsking(false); }}
        status="warning"
        title={t("editNode.shareTitle", { name })}
        description={
          <div className="flex flex-col gap-3 text-left">
            <ol className="m-0 flex list-decimal flex-col gap-2 pl-5">
              <li>{t("editNode.shareRisk1")}</li>
              <li>{t("editNode.shareRisk2")}</li>
              <li>{t("editNode.shareRisk3")}</li>
            </ol>
            <p className="m-0">{t("editNode.shareTeamRisk")}</p>
            <Checkbox label={t("editNode.shareUnderstand")} checked={understood} onCheckedChange={setUnderstood} />
          </div>
        }
        onConfirm={() => { if (!understood) return; setAsking(false); onChange(true); }}
        confirmLabel={t("editNode.shareConfirm")}
        // Shown from the start, waiting on the acknowledgement below.
        confirmDisabled={!understood}
      />
    </div>
  );
}
