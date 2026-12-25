import { Icon } from "@iconify/react";
import { toast } from "react-hot-toast";

import { useShareDialog } from "../../../hooks/useShareDialog";
import { getClipDetails, openClipEditor, revealClip } from "../../../services/clip-service";
import { parseErrorMessage } from "../../../utils/error-utils";
import { logWarn } from "../../../utils/logging-utils";
import { Button } from "../../ui/buttons/Button";
import type { MadeClip } from "../useClipRender";
import { NoticeBar } from "./NoticeBar";
import type { Translate } from "./shared";

const BYTES_PER_MEGABYTE = 1_000_000;

function nameOf(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

export function ResultBar({
  made,
  color,
  disabled,
  onDismiss,
  t,
}: {
  made: MadeClip;
  color: string;
  disabled: boolean;
  onDismiss: () => void;
  t: Translate;
}) {
  const { openShare, isSharing } = useShareDialog();
  const file = nameOf(made.path);
  const name = file.replace(/\.[^.]+$/, "");
  const failed = (e: unknown) => toast.error(parseErrorMessage(e));

  const share = async () => {
    const details = await getClipDetails(made.path).catch((e) => {
      logWarn(`Could not read what the new clip shows: ${e}`);
      return null;
    });
    await openShare(
      { kind: "clip", path: made.path },
      {
        kind: "clip",
        name,
        preview: null,
        durationSeconds: made.durationSeconds,
        server: details?.server ?? null,
      },
    );
  };

  return (
    <NoticeBar
      icon="solar:check-circle-bold"
      color={color}
      text={t("clips.editor.result.saved", { file, size: (made.sizeBytes / BYTES_PER_MEGABYTE).toFixed(1) })}
      onDismiss={onDismiss}
      t={t}
    >
      {!made.gif && (
        <>
          <Button
            variant="secondary"
            size="xs"
            disabled={disabled}
            onClick={() => void openClipEditor(made.path, name).catch(failed)}
            icon={<Icon icon="solar:pen-bold" className="h-4 w-4" />}
          >
            {t("clips.editor.result.edit")}
          </Button>
          <Button
            variant="secondary"
            size="xs"
            disabled={isSharing(made.path)}
            onClick={() => void share()}
            icon={<Icon icon="solar:share-bold" className="h-4 w-4" />}
          >
            {t("clips.gallery.share")}
          </Button>
        </>
      )}
      <Button
        variant="secondary"
        size="xs"
        onClick={() => void revealClip(made.path).catch(failed)}
        icon={<Icon icon="solar:folder-with-files-bold" className="h-4 w-4" />}
      >
        {t("clips.gallery.reveal")}
      </Button>
    </NoticeBar>
  );
}
