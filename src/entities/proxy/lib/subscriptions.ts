import { create } from "zustand";
import { proxySubList, proxySubUpdate } from "../model/api";
import type { ProxySubscription } from "../model/types";
import { useProxy } from "./useProxy";

type SubscriptionsStore = {
  subs: ProxySubscription[];
  status: "idle" | "loading" | "ready" | "error";
  /** Subscriptions being read again now, by id. */
  updating: Record<string, boolean>;
  /** The subscription the Edit subscription dialog is open on; null is closed. */
  editing: string | null;
  /** The tab Add proxies opens on: pasted lines, or a subscription link. */
  importTab: "paste" | "subscription";
  load: () => Promise<void>;
  /** Reads it again; resolves to what changed, or throws why it could not. */
  update: (id: string) => Promise<{ added: number; changed: number; removed: number }>;
  setEditing: (id: string | null) => void;
  /** Opens Add proxies on `tab`. */
  openImporter: (tab: "paste" | "subscription") => void;
};

/// The Proxies page's subscriptions. Their nodes are proxies like any other
/// (`useProxy`), each carrying the subscription's id.
export const useSubscriptions = create<SubscriptionsStore>((set, get) => ({
  subs: [],
  status: "idle",
  updating: {},
  editing: null,
  importTab: "paste",
  load: async () => {
    if (get().status === "idle") set({ status: "loading" });
    try {
      set({ subs: await proxySubList(), status: "ready" });
    } catch {
      set({ status: "error" });
    }
  },
  update: async (id) => {
    set((s) => ({ updating: { ...s.updating, [id]: true } }));
    try {
      const r = await proxySubUpdate(id);
      await useProxy.getState().reload();
      return r;
    } finally {
      set((s) => { const u = { ...s.updating }; delete u[id]; return { updating: u }; });
      await get().load();
    }
  },
  setEditing: (editing) => set({ editing }),
  openImporter: (tab) => {
    set({ importTab: tab });
    useProxy.getState().setBulkOpen(true);
  },
}));
