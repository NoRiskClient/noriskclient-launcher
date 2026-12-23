import { create } from "zustand";

import { keyboardBinding, printedLabel } from "../utils/keybinds";
import { isWindows } from "../utils/platform";

interface KeyboardLayoutApi {
  getLayoutMap?: () => Promise<Iterable<[string, string]>>;
}

interface KeyboardLayoutStore {
  labels: ReadonlyMap<string, string>;
  learn: (entries: Iterable<[string, string]>) => void;
}

export const useKeyboardLayoutStore = create<KeyboardLayoutStore>((set, get) => ({
  labels: new Map(),
  learn: (entries) => {
    const labels = new Map(get().labels);
    for (const [code, character] of entries) {
      const binding = keyboardBinding(code, isWindows());
      const label = printedLabel(code, character);
      if (binding && label) labels.set(binding, label);
    }
    set({ labels });
  },
}));

let detection: Promise<void> | undefined;

export function detectKeyboardLayout(): Promise<void> {
  const { keyboard } = navigator as Navigator & { keyboard?: KeyboardLayoutApi };
  detection ??= Promise.resolve(keyboard?.getLayoutMap?.())
    .then((layout) => layout && useKeyboardLayoutStore.getState().learn(layout))
    .catch(() => undefined);
  return detection;
}
