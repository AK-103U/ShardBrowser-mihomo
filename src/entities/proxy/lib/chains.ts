import { useEffect, useState } from "react";
import { create } from "zustand";
import { settingsGet } from "../../settings";

/** The hop limit a chain starts with, and the highest Settings allows. */
export const DEFAULT_MAX_HOPS = 3;
export const MIN_MAX_HOPS = 2;
export const HIGHEST_MAX_HOPS = 10;

type ChainEditorStore = {
  /** What the chain editor is open on: a chain's id to edit, or null for a
   *  new one that starts with `hops` (the selection it was made from). Null
   *  when the editor is closed. */
  editing: { id: string | null; hops: string[] } | null;
  /** New chain; `hops` in order, first nearest this computer. */
  openNew: (hops?: string[]) => void;
  openEdit: (id: string) => void;
  close: () => void;
};

/// Where the chain editor is opened from (the Proxies page's More menu, the
/// bulk bar, Peek's Edit on a chain); the page mounts the editor once.
export const useChainEditor = create<ChainEditorStore>((set) => ({
  editing: null,
  openNew: (hops = []) => set({ editing: { id: null, hops } }),
  openEdit: (id) => set({ editing: { id, hops: [] } }),
  close: () => set({ editing: null }),
}));

/// The Settings limit on a chain's hops, read once per mount (3 until read).
export function useMaxHops(): number {
  const [max, setMax] = useState(DEFAULT_MAX_HOPS);
  useEffect(() => {
    let alive = true;
    settingsGet().then((s) => { if (alive) setMax(clampHops(s.chain_max_hops)); }, () => {});
    return () => { alive = false; };
  }, []);
  return max;
}

/// A stored limit as one the editor uses: absent or out of range is the default's side of it.
export const clampHops = (n: number | undefined): number =>
  n == null || !Number.isFinite(n) ? DEFAULT_MAX_HOPS : Math.min(HIGHEST_MAX_HOPS, Math.max(MIN_MAX_HOPS, Math.round(n)));
