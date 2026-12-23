import { useTranslation } from "react-i18next";
import type { ModProblem } from "../../lib/fabric-mod-problems";

export function ModProblemList({ problems }: { problems: ModProblem[] }) {
  const { t } = useTranslation();
  return (
    <div className="rounded-lg border-l-[3px] border-red-400 bg-red-400/10 p-4 text-left">
      <p className="font-smallcaps text-base leading-tight text-red-400">{t("crash_modal.mods.title")}</p>
      <ul className="custom-scrollbar mt-2 max-h-60 space-y-2 overflow-y-auto">
        {problems.map((problem) => (
          <li key={JSON.stringify(problem)} className="break-words font-minecraft text-base leading-snug text-gray-200">
            {t(`crash_modal.mods.${problem.kind}`, { ...problem })}
          </li>
        ))}
      </ul>
    </div>
  );
}
