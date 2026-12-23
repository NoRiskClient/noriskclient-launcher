import { useEffect, useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useOrphanedProfilesStore } from "../../store/orphaned-profiles-store";
import { BannerCard } from "../ui/BannerCard";
import { Button } from "../ui/buttons/Button";
import { OrphanedProfilesModal } from "../modals/OrphanedProfilesModal";

export function OrphanedProfilesBanner() {
  const { t } = useTranslation();
  const { orphans, load, hide, ignore } = useOrphanedProfilesStore();
  const [isReviewing, setIsReviewing] = useState(false);

  useEffect(() => {
    load();
  }, [load]);

  if (orphans.length === 0) return null;

  return (
    <>
      <BannerCard className="mb-4 flex-shrink-0" onDismiss={hide} dismissTitle={t("common.close_banner")}>
        <div className="flex flex-wrap items-center gap-3 pr-8 font-minecraft">
          <Icon icon="solar:folder-with-files-bold" className="h-6 w-6 flex-shrink-0 text-accent" />
          <div className="min-w-0 flex-1 basis-60">
            <p className="text-sm text-white">{t("profiles.orphaned.found", { count: orphans.length })}</p>
            <p className="mt-0.5 text-xs text-white/60">{t("profiles.orphaned.foundHint")}</p>
          </div>
          <div className="ml-auto flex items-center gap-2">
            <Button variant="ghost" size="sm" onClick={ignore}>
              {t("profiles.orphaned.ignore")}
            </Button>
            <Button variant="default" size="sm" onClick={() => setIsReviewing(true)}>
              {t("profiles.orphaned.review")}
            </Button>
          </div>
        </div>
      </BannerCard>
      {isReviewing && <OrphanedProfilesModal onClose={() => setIsReviewing(false)} />}
    </>
  );
}
