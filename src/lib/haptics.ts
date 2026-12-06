import { isMobile } from "./platform";

function impact(style: "light" | "medium") {
  if (!isMobile) return;
  import("@tauri-apps/plugin-haptics")
    .then((haptics) => haptics.impactFeedback(style))
    .catch(() => {});
}

export const tapHaptic = () => impact("light");

export const likeHaptic = () => impact("medium");
