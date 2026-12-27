import { toast } from "react-hot-toast";
import i18n from "../i18n/i18n";
import * as WorldService from "../services/world-service";
import { useAppDragDropStore } from "../store/appStore";
import { parseErrorMessage } from "../utils/error-utils";
import { worldNameOf } from "./dropped-content";

export async function importWorlds(profileId: string, paths: string[]): Promise<void> {
  const nameOf = (path: string) => worldNameOf(path) || i18n.t("worlds.imported_world");
  const id = toast.loading(
    paths.length === 1
      ? i18n.t("worlds.importing", { name: nameOf(paths[0]) })
      : i18n.t("dragdrop.importing_worlds", { count: paths.length }),
  );

  const imported: string[] = [];
  const errors: unknown[] = [];
  for (const path of paths) {
    try {
      imported.push(...(await WorldService.importWorld(profileId, path, nameOf(path))));
    } catch (error) {
      errors.push(error);
    }
  }

  if (imported.length > 0) {
    const message =
      imported.length === 1
        ? i18n.t("worlds.import_success", { name: imported[0] })
        : i18n.t("dragdrop.worlds_imported_success", { count: imported.length });
    toast.success(message, { id, duration: 4000 });
    useAppDragDropStore.getState().triggerWorldsRefresh();
  }
  if (errors.length > 0) {
    toast.error(
      i18n.t(paths.length === 1 ? "worlds.import_failed" : "dragdrop.worlds_import_failed", {
        error: parseErrorMessage(errors[0]),
      }),
      imported.length > 0 ? undefined : { id },
    );
  }
}
