import { AddIcon, ExternalLinkIcon, RouteIcon } from "../../../shared/icons";
import { useT } from "../../../shared/i18n";
import { HeaderMenu } from "../../../widgets/PageHeader/HeaderMenu";
import { useChainEditor, useSubscriptions } from "../../../entities/proxy";
import { menuItemsFor } from "../../commands";
import { buyProxies } from "../lib/buyProxies";

/// The Proxies header's `…` menu: the page's commands from the registry
/// (E4), and ProxyShard's shop (owner default: "Buy proxies" lives here and
/// in the empty state, CRAFT-25), a link out rather than a command.
export function ProxiesMoreMenu() {
  const t = useT();
  return (
    <HeaderMenu
      items={[
        ...menuItemsFor("pageMenu", "proxies", { ids: [] }),
        { label: t("proxiesMoreMenu.newChain"), icon: <RouteIcon className="size-3.5" />, onSelect: () => useChainEditor.getState().openNew() },
        { label: t("proxiesMoreMenu.addSubscription"), icon: <AddIcon className="size-3.5" />, onSelect: () => useSubscriptions.getState().openImporter("subscription") },
        { label: t("proxiesMoreMenu.buy"), icon: <ExternalLinkIcon className="size-3.5" />, onSelect: buyProxies },
      ]}
    />
  );
}
