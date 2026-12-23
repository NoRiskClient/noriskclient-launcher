import { useEffect } from 'react';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
import { type UnlistenFn, type Event as TauriEvent } from '@tauri-apps/api/event';
import type { PhysicalPosition } from '@tauri-apps/api/window'; // For payload.position
import { toast } from 'react-hot-toast';

import { useAppDragDropStore, type DragHover } from '../store/appStore'; // Use the real store
import { useProfileStore } from '../store/profile-store'; // Import useProfileStore
import { useImportConfirmStore } from '../store/import-confirm-store';
import { DROP_TARGET_LABELS, groupByTarget, isModpackFile, type DropTarget } from '../lib/dropped-content';
import { parseErrorMessage } from '../utils/error-utils';
import { logInfo } from '../utils/logging-utils';
import i18n from '../i18n/i18n';
import * as ContentService from '../services/content-service';
import * as WorldService from '../services/world-service'; // Import WorldService
import { ContentType as BackendContentType } from '../types/content';

// Define the expected structure of the drag-drop event payload based on common Tauri patterns
interface WebviewDragDropPayload {
  type: 'enter' | 'over' | 'drop' | 'leave';
  paths?: string[];
  position?: PhysicalPosition;
}

// Simple cache for deduplicating rapid drop events
const recentlyProcessedPaths = new Set<string>();
const PROCESS_COOLDOWN_MS = 1500; // Cooldown period in milliseconds

const CONTENT_TYPES: Partial<Record<DropTarget, BackendContentType>> = {
  Mod: BackendContentType.Mod,
  ResourcePack: BackendContentType.ResourcePack,
  ShaderPack: BackendContentType.ShaderPack,
  DataPack: BackendContentType.DataPack,
};

const fileNameOf = (path: string) => path.split(/[/\\]/).pop() || path;

async function groupDrop(paths: string[]): Promise<Map<DropTarget, string[]>> {
  const kinds = await ContentService.detectDroppedContent(paths);
  return groupByTarget(paths, kinds, useAppDragDropStore.getState().activeDropContentType);
}

async function describeHover(paths: string[]): Promise<DragHover> {
  const fileNames = paths.map(fileNameOf);
  if (!useAppDragDropStore.getState().openProfileId) {
    return { kind: paths.some(isModpackFile) ? 'modpack' : 'unsupported', fileNames };
  }

  const targets = [...(await groupDrop(paths)).keys()].filter((target) => target !== 'Unknown');
  if (targets.length === 0) return { kind: 'unsupported', fileNames };
  if (targets.includes('Modpack')) return { kind: 'modpack', fileNames, targets };
  return { kind: targets.every((target) => target === 'World') ? 'world' : 'content', fileNames, targets };
}

async function requestModpackImport(path: string) {
  if (useProfileStore.getState().isPathImporting(path)) {
    toast.error(i18n.t('dragdrop.already_importing'));
    return;
  }
  await useImportConfirmStore.getState().requestImport(path);
}

async function importWorlds(profileId: string, paths: string[]) {
  const id = toast.loading(i18n.t('dragdrop.importing_worlds', { count: paths.length }));
  const results = await Promise.allSettled(
    paths.map((path) => WorldService.importWorld(profileId, path, fileNameOf(path))),
  );
  const failed = results.filter((result) => result.status === 'rejected');
  const imported = results.length - failed.length;

  if (imported > 0) {
    toast.success(i18n.t('dragdrop.worlds_imported_success', { count: imported }), { id, duration: 4000 });
    useAppDragDropStore.getState().triggerWorldsRefresh();
  }
  if (failed.length > 0) {
    toast.error(
      i18n.t('dragdrop.worlds_import_failed', { error: parseErrorMessage(failed[0].reason) }),
      imported > 0 ? undefined : { id },
    );
  }
}

async function importFiles(profileId: string, target: DropTarget, paths: string[]) {
  const contentType = CONTENT_TYPES[target];
  const itemType = i18n.t(DROP_TARGET_LABELS[target] ?? target);
  const id = toast.loading(i18n.t('dragdrop.importing_content', { count: paths.length, itemType }));
  try {
    if (contentType) {
      await ContentService.installLocalContentToProfile({
        profile_id: profileId,
        file_paths: paths,
        content_type: contentType,
      });
      useAppDragDropStore.getState().triggerRefresh(contentType);
    } else {
      await ContentService.importSchematicsToProfile(profileId, paths);
    }
    toast.success(i18n.t('dragdrop.content_import_success', { count: paths.length, itemType }), { id });
  } catch (error) {
    toast.error(
      i18n.t('dragdrop.content_import_failed', { itemType, error: parseErrorMessage(error) }),
      { id },
    );
  }
}

async function importIntoProfile(profileId: string, paths: string[]) {
  const { Modpack: modpacks, World: worlds, Unknown: unknown, ...files } =
    Object.fromEntries(await groupDrop(paths)) as Partial<Record<DropTarget, string[]>>;

  if (unknown) {
    toast.error(i18n.t('dragdrop.not_recognized', { files: unknown.map(fileNameOf).join(', ') }));
  }
  if (worlds) await importWorlds(profileId, worlds);
  for (const [target, targetPaths] of Object.entries(files)) {
    await importFiles(profileId, target as DropTarget, targetPaths);
  }
  if (modpacks) await requestModpackImport(modpacks[0]);
}

async function handleDrop(paths: string[]) {
  const { openProfileId } = useAppDragDropStore.getState();
  if (openProfileId) {
    await importIntoProfile(openProfileId, paths);
    return;
  }
  const modpack = paths.find(isModpackFile);
  if (modpack) {
    await requestModpackImport(modpack);
  } else {
    toast(i18n.t('dragdrop.drop_hint'));
  }
}

export function useGlobalDragAndDrop() {
  useEffect(() => {
    let unlistenDragDrop: UnlistenFn | undefined;
    let latestHover = 0;

    const showHover = async (paths: string[]) => {
      const hover = ++latestHover;
      const description = await describeHover(paths);
      if (hover === latestHover) useAppDragDropStore.getState().setDragHover(description);
    };
    const hideHover = () => {
      latestHover++;
      useAppDragDropStore.getState().setDragHover(null);
    };

    const onDragDrop = async ({ type, paths = [] }: WebviewDragDropPayload) => {
      if (type === 'over') return;
      if (type !== 'enter') hideHover();
      if (useAppDragDropStore.getState().syncPacksDropActive || paths.length === 0) return;

      if (type === 'enter') {
        await showHover(paths);
      } else if (type === 'drop') {
        const pathKey = paths.slice().sort().join('|');
        if (recentlyProcessedPaths.has(pathKey)) return;
        recentlyProcessedPaths.add(pathKey);
        setTimeout(() => recentlyProcessedPaths.delete(pathKey), PROCESS_COOLDOWN_MS);

        logInfo(`[DragDrop] Processing drop of ${paths.length} file(s)`);
        await handleDrop(paths);
      }
    };

    const setupListener = async () => {
      try {
        unlistenDragDrop = await getCurrentWebviewWindow().onDragDropEvent((event: TauriEvent<unknown>) =>
          onDragDrop(event.payload as WebviewDragDropPayload).catch((error) => {
            console.error('[DragDrop] Failed to handle the drop:', error);
            toast.error(parseErrorMessage(error));
          }),
        );
      } catch (error) {
        console.error('[DragDrop] Failed to set up drag and drop listener:', error);
        toast.error(i18n.t('dragdrop.listener_init_failed'));
      }
    };

    setupListener();

    return () => unlistenDragDrop?.();
  }, []); // Empty dependency array ensures this effect runs only once on mount and cleans up on unmount
}
