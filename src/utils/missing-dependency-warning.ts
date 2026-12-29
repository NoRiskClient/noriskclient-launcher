import { toast } from "react-hot-toast";
import i18n from "../i18n/i18n";

export function warnAboutMissingDependencies(textKey: string, mods: string[], title?: string): void {
  if (mods.length === 0) return;
  toast(i18n.t(textKey, { title, mods: mods.join(", ") }), { icon: "⚠️", duration: 10000 });
}
