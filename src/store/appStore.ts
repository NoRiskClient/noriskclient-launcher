import { create } from 'zustand';
import type { DropTarget } from '../lib/dropped-content';
import type { ContentType as BackendContentType } from '../types/content';

export type DragHoverKind = 'modpack' | 'content' | 'world' | 'unsupported';

export interface DragHover {
  kind: DragHoverKind;
  fileNames: string[];
  targets?: DropTarget[];
}

export interface AppDragDropState {
  openProfileId: string | null;
  activeDropContentType: BackendContentType | null;
  syncPacksDropActive: boolean;
  setSyncPacksDropActive: (active: boolean) => void;
  dragHover: DragHover | null;
  setDragHover: (hover: DragHover | null) => void;
  setOpenProfileId: (profileId: string | null) => void;
  setActiveDropContentType: (contentType: BackendContentType | null) => void;
  refreshCallbackMap: Map<BackendContentType, () => void>; // Map to store refresh callbacks by content type
  registerRefreshCallback: (contentType: BackendContentType, callback: () => void) => void;
  unregisterRefreshCallback: (contentType: BackendContentType) => void;
  triggerRefresh: (contentType: BackendContentType) => void;
  worldsRefreshCallback: (() => void) | null; // Callback for refreshing worlds list
  registerWorldsRefreshCallback: (callback: () => void) => void;
  unregisterWorldsRefreshCallback: () => void;
  triggerWorldsRefresh: () => void;
}

export const useAppDragDropStore = create<AppDragDropState>((set, get) => ({
  openProfileId: null,
  activeDropContentType: null,
  syncPacksDropActive: false,
  setSyncPacksDropActive: (active) => set({ syncPacksDropActive: active }),
  dragHover: null,
  setDragHover: (hover) => {
    const current = get().dragHover;
    if (current === hover) return;
    if (
      current &&
      hover &&
      current.kind === hover.kind &&
      current.fileNames.length === hover.fileNames.length &&
      current.fileNames.every((name, index) => name === hover.fileNames[index])
    ) {
      return;
    }
    set({ dragHover: hover });
  },
  setOpenProfileId: (profileId) => set({ openProfileId: profileId }),
  setActiveDropContentType: (contentType) => set({ activeDropContentType: contentType }),
  refreshCallbackMap: new Map(),
  registerRefreshCallback: (contentType, callback) => {
    set((state) => ({
      refreshCallbackMap: new Map(state.refreshCallbackMap).set(contentType, callback),
    }));
  },
  unregisterRefreshCallback: (contentType) => {
    set((state) => {
      const newMap = new Map(state.refreshCallbackMap);
      newMap.delete(contentType);
      return { refreshCallbackMap: newMap };
    });
  },
  triggerRefresh: (contentType) => {
    const callback = get().refreshCallbackMap.get(contentType);
    if (callback) {
      callback();
    }
  },
  worldsRefreshCallback: null,
  registerWorldsRefreshCallback: (callback) => {
    set({ worldsRefreshCallback: callback });
  },
  unregisterWorldsRefreshCallback: () => {
    set({ worldsRefreshCallback: null });
  },
  triggerWorldsRefresh: () => {
    const callback = get().worldsRefreshCallback;
    if (callback) {
      callback();
    }
  },
})); 