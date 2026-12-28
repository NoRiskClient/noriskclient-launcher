import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { Icon } from "@iconify/react";
import { SkinRenderer } from "@noriskclient/nrc-skin-renderer/react";
import { Modal } from "../ui/Modal";
import { Button } from "../ui/buttons/Button";
import { PLAIN_TEXT } from "../ui/typography";
import { WebGLBoundary } from "../WebGLBoundary";
import { useLauncherAdsStore, type AdOptInStep } from "../../store/launcher-ads-store";
import { useLegalStore } from "../../store/legal-store";
import { useLauncherPrompt } from "../../store/launcher-prompts-store";
import { useActiveSkinTexture } from "../../hooks/useActiveSkinTexture";
import { trackEvent } from "../../services/analytics-service";
import { shouldShowAdDialog } from "../../lib/ads-optin";
import type { AdConsentAnswer } from "../../services/ads-service";
import { CUDDLE_EMOTE } from "./AdPauseDialog";
import { MAIN_AD_SLOT } from "./AdCard";

const POINTS = [
  { icon: "solar:hand-heart-bold", key: "ads.dialog.point.optional" },
  { icon: "solar:pause-circle-bold", key: "ads.dialog.point.pause" },
  { icon: "solar:gift-bold", key: "ads.dialog.point.rewards" },
];

export function AdOptInDialog() {
  const firstRunSkipped = useLegalStore((state) => state.firstRunSkipped);
  const settled = useLauncherAdsStore((state) => state.synced && state.choiceLoaded && state.startsChecked);
  const due = useLauncherAdsStore(
    (state) =>
      state.active && !!state.slots[MAIN_AD_SLOT] && shouldShowAdDialog(state.record, state.launcherStarts),
  );
  const step = useLauncherAdsStore((state) => state.optInStep);
  const setStep = useLauncherAdsStore((state) => state.setOptInStep);
  const skin = useActiveSkinTexture();
  const visible = useLauncherPrompt("ads-optin", step !== null ? true : settled ? due && !firstRunSkipped : undefined);

  if (!visible) return null;
  return <AdOptInModal step={step ?? "ask"} onStep={setStep} skin={skin} />;
}

interface AdOptInModalProps {
  step: AdOptInStep;
  onStep: (step: AdOptInStep | null) => void;
  skin: ReturnType<typeof useActiveSkinTexture>;
}

function AdOptInModal({ step, onStep, skin }: AdOptInModalProps) {
  const { t } = useTranslation();
  const choose = useLauncherAdsStore((state) => state.choose);
  const answerConsent = useLauncherAdsStore((state) => state.answerConsentWhenAsked);

  useEffect(() => {
    void trackEvent(step === "ask" ? "ads_optin_shown" : "ads_consent_shown", { source: "dialog" });
  }, [step]);

  const accept = () => {
    choose("on");
    void trackEvent("ads_optin_accepted", { source: "dialog" });
  };

  const decline = () => {
    choose("off");
    void trackEvent("ads_optin_declined", { source: "dialog" });
  };

  const consent = (answer: AdConsentAnswer) => {
    answerConsent(answer);
    void trackEvent("ads_optin_consent", { answer });
    onStep(null);
  };

  return (
    <Modal
      title={step === "ask" ? t("ads.dialog.title") : t("ads.consent.title")}
      titleIcon={
        <Icon
          icon={step === "ask" ? "solar:heart-bold" : "solar:shield-check-bold"}
          className={step === "ask" ? "w-6 h-6 text-rose-300" : "w-6 h-6 text-emerald-300"}
        />
      }
      titleClassName={PLAIN_TEXT}
      onClose={() => {}}
      closeOnClickOutside={false}
      hideCloseButton
      width="lg"
      className="animate-in fade-in zoom-in-95 duration-300"
      footer={
        step === "ask" ? (
          <div className="grid grid-cols-2 gap-3">
            <Button variant="flat-secondary" className={PLAIN_TEXT} onClick={decline}>
              {t("ads.dialog.decline")}
            </Button>
            <div className="relative">
              <Button variant="success" className={`w-full ${PLAIN_TEXT}`} onClick={accept}>
                {t("ads.dialog.accept")}
              </Button>
              <span className="pointer-events-none absolute -top-2.5 right-3 flex items-center gap-1 rounded-full bg-amber-300 px-2 py-0.5 font-minecraft text-[11px] normal-case text-black">
                <Icon icon="solar:gift-bold" className="h-3 w-3" />
                {t("ads.dialog.soon")}
              </span>
            </div>
          </div>
        ) : (
          <div className="flex items-center gap-3">
            <Button variant="flat-secondary" className={PLAIN_TEXT} onClick={() => consent("customize")}>
              {t("ads.consent.customize")}
            </Button>
            <Button variant="flat-secondary" className={`ml-auto ${PLAIN_TEXT}`} onClick={() => consent("reject")}>
              {t("ads.consent.reject")}
            </Button>
            <Button variant="success" className={PLAIN_TEXT} onClick={() => consent("accept")}>
              {t("ads.consent.accept")}
            </Button>
          </div>
        )
      }
    >
      <div className="p-6 flex flex-col gap-5 font-minecraft normal-case select-none">
        <div className="flex gap-7">
          <div className="w-56 h-72 shrink-0 animate-in fade-in duration-700">
            {skin.textureUrl && (
              <WebGLBoundary label="ad-optin preview" fallback={null}>
                <SkinRenderer
                  textureUrl={skin.textureUrl}
                  variant={skin.variant}
                  emote={CUDDLE_EMOTE}
                  emoteLoop
                  zoom={1.75}
                  draggable
                  dragAxis="yaw"
                  fps={30}
                  style={{ width: "100%", height: "100%" }}
                />
              </WebGLBoundary>
            )}
          </div>
          <div className="flex-1 min-w-0 h-72 flex flex-col gap-3">
            {step === "ask" ? (
              <>
                <p className="text-lg text-white">{t("ads.dialog.headline")}</p>
                <p className="custom-scrollbar flex-1 min-h-0 overflow-y-auto pr-2 text-sm text-white/70 leading-relaxed whitespace-pre-line">
                  {t("ads.dialog.text")}
                </p>
              </>
            ) : (
              <>
                <p className="text-lg text-white">{t("ads.consent.headline")}</p>
                <p className="text-sm text-white/70 leading-relaxed">{t("ads.consent.text")}</p>
              </>
            )}
          </div>
        </div>
        {step === "ask" && (
          <ul className="flex items-center justify-center gap-6 border-t border-white/10 pt-4">
            {POINTS.map((point) => (
              <li key={point.key} className="flex items-center gap-2 text-sm text-white/70">
                <Icon icon={point.icon} className="w-4 h-4 shrink-0 text-emerald-300" />
                {t(point.key)}
              </li>
            ))}
          </ul>
        )}
      </div>
    </Modal>
  );
}
