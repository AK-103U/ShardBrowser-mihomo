import { create } from "zustand";
import { mihomoDownload, mihomoStatus } from "../model/api";
import type { MihomoStatus } from "../model/types";

type MihomoStore = {
  status: MihomoStatus | null;
  load: () => Promise<MihomoStatus | null>;
  /** Downloads it, following the progress; resolves once it is installed. */
  download: () => Promise<void>;
  /** Installed, or downloaded now: what a test or a start of a node waits for. */
  ensure: () => Promise<void>;
};

let downloading: Promise<void> | null = null;

/// The Mihomo component: whether it is on this computer, its download, and
/// what it runs. Read on demand; a download polls until it is done.
export const useMihomo = create<MihomoStore>((set, get) => ({
  status: null,
  load: async () => {
    try {
      const status = await mihomoStatus();
      set({ status });
      return status;
    } catch {
      return null;
    }
  },
  download: () => {
    if (downloading) return downloading;
    downloading = (async () => {
      try {
        await mihomoDownload();
        for (;;) {
          const s = await get().load();
          if (!s || s.installed || s.downloading == null) break;
          await new Promise((r) => setTimeout(r, 200));
        }
      } finally {
        downloading = null;
      }
    })();
    return downloading;
  },
  ensure: async () => {
    const s = get().status ?? (await get().load());
    if (s?.installed) return;
    await get().download();
  },
}));
