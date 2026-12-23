import { useCallback, useEffect, useMemo, useState } from "react";
import { toast } from "react-hot-toast";
import { useTranslation } from "react-i18next";

import { editProfileOptions, getProfileOptions } from "../services/game-options-service";
import type { GameOption } from "../types/gameOptions";
import { parseErrorMessage } from "../utils/error-utils";
import { applyEdits, createOptionsSaver } from "../utils/game-options";
import { logError } from "../utils/logging-utils";
import { translateApiError } from "../utils/nrc-error-translations";
import { TYPING_SAVE_DELAY_MS } from "../utils/profile-patch";
import { useLatest } from "./useLatest";

export type GameOptionsState =
  | { status: "loading" }
  | { status: "missing" }
  | { status: "error"; message: string }
  | { status: "ready"; options: GameOption[] };

export interface GameOptionsEditor {
  state: GameOptionsState;
  reload: () => Promise<void>;
  edit: (key: string, value: string) => void;
}

export function useGameOptions(profileId: string): GameOptionsEditor {
  const { t } = useTranslation();
  const [state, setState] = useState<GameOptionsState>({ status: "loading" });

  const saver = useMemo(
    () =>
      createOptionsSaver(
        (edits) => editProfileOptions(profileId, edits),
        (error) => onSaveError.current(error),
        TYPING_SAVE_DELAY_MS,
      ),
    [profileId],
  );

  const reload = useCallback(async () => {
    await saver.flush();
    try {
      const options = await getProfileOptions(profileId);
      setState(
        options
          ? { status: "ready", options: applyEdits(options, saver.pending()) }
          : { status: "missing" },
      );
    } catch (error) {
      const message = parseErrorMessage(error);
      logError(`Failed to load game options of profile ${profileId}: ${message}`);
      setState({ status: "error", message });
    }
  }, [profileId, saver]);

  const onSaveError = useLatest((error: unknown) => {
    logError(`Failed to save game options of profile ${profileId}: ${parseErrorMessage(error)}`);
    toast.error(t("profiles.settings.saveError", { error: translateApiError(error) }));
    void reload();
  });

  const edit = useCallback(
    (key: string, value: string) => {
      setState((current) =>
        current.status === "ready"
          ? { ...current, options: applyEdits(current.options, [{ key, value }]) }
          : current,
      );
      saver.queue({ key, value });
    },
    [saver],
  );

  useEffect(() => () => void saver.flush(), [saver]);

  return { state, reload, edit };
}
