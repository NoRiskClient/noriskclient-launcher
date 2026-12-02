import { createPortal } from "react-dom";
import { useLauncherAdsStore } from "../../store/launcher-ads-store";

export function AdConsentOverlay() {
  const showsDialog = useLauncherAdsStore((state) => state.active && state.consent === "dialog");

  if (!showsDialog) return null;

  return createPortal(<div className="fixed inset-0 z-[10000] bg-black/70" aria-hidden="true" />, document.body);
}
