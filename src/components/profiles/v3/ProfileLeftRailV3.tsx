/**
 * ProfileLeftRailV3 — einheitliche Linke-Achsen-Navigation fuer den
 * Detail-View. Merged die frueheren Main-Tabs (content/worlds/screenshots/logs)
 * und Content-Typen (mods/resourcepacks/...) zu einer Achse mit 2 Sektionen.
 */

import type React from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import type { Profile } from "../../../types/profile";
import type { LocalContentType } from "../../../hooks/useLocalContentManager";

export type NavKey =
  | "mods" | "resourcepacks" | "shaderpacks" | "datapacks" | "nrc"
  | "worlds" | "screenshots" | "logs" | "files";

export interface ContentTab {
  key: NavKey;
  contentType: LocalContentType;
  icon: string;
  labelKey: string;
  nameKey: string;
  pluralKey: string;
  addKey: string;
}

export const CONTENT_TABS: ContentTab[] = [
  { key: "mods", contentType: "Mod", icon: "solar:bolt-bold-duotone", labelKey: "profiles.content.mods", nameKey: "profiles.content.mod", pluralKey: "profiles.content.mods", addKey: "profiles.content.addMods" },
  { key: "resourcepacks", contentType: "ResourcePack", icon: "solar:gallery-bold-duotone", labelKey: "profiles.content.resourcePacks", nameKey: "profiles.content.resourcePack", pluralKey: "profiles.content.resourcePacks", addKey: "profiles.content.addResourcePacks" },
  { key: "shaderpacks", contentType: "ShaderPack", icon: "solar:sun-bold-duotone", labelKey: "profiles.content.shaderPacks", nameKey: "profiles.content.shaderPack", pluralKey: "profiles.content.shaderPacks", addKey: "profiles.content.addShaderPacks" },
  { key: "datapacks", contentType: "DataPack", icon: "solar:database-bold-duotone", labelKey: "profiles.content.dataPacks", nameKey: "profiles.content.dataPack", pluralKey: "profiles.content.dataPacks", addKey: "profiles.content.addDataPacks" },
  { key: "nrc", contentType: "NoRiskMod", icon: "solar:shield-check-bold-duotone", labelKey: "profiles.content.noriskClient", nameKey: "profiles.content.noriskMod", pluralKey: "profiles.content.noriskMods", addKey: "profiles.content.addNoriskMods" },
];

export const contentTabOf = (key: NavKey) => CONTENT_TABS.find((tab) => tab.key === key);

export const navKeyOf = (contentType: LocalContentType) =>
  CONTENT_TABS.find((tab) => tab.contentType === contentType)?.key ?? "mods";

interface NavItem {
  key: NavKey;
  icon: string;
  labelKey: string;
  count?: number;
}

interface NavGroup {
  labelKey: string;
  items: NavItem[];
}

interface ProfileLeftRailV3Props {
  profile: Profile;
  activeNavItem: NavKey;
  onNavChange: (k: NavKey) => void;
}

export function ProfileLeftRailV3({ profile, activeNavItem, onNavChange }: ProfileLeftRailV3Props) {
  const { t } = useTranslation();

  const modCount = profile.mod_count ?? profile.mods?.length ?? 0;

  const groups: NavGroup[] = [
    {
      labelKey: "profiles.tabs.content",
      items: CONTENT_TABS.filter(({ key }) => key !== "nrc").map(({ key, icon, labelKey }) => ({
        key,
        icon,
        labelKey,
        count: key === "mods" ? modCount : undefined,
      })),
    },
    {
      labelKey: "profiles.v3.leftRail.world",
      items: [
        { key: "worlds",      icon: "solar:planet-bold-duotone",      labelKey: "profiles.tabs.worlds" },
        { key: "screenshots", icon: "solar:camera-bold-duotone",      labelKey: "profiles.tabs.screenshots" },
        { key: "logs",        icon: "solar:code-square-bold-duotone", labelKey: "profiles.tabs.logs" },
        { key: "files",       icon: "solar:folder-bold",              labelKey: "profiles.tabs.files" },
      ],
    },
  ];

  return (
    <nav className="flex-1 min-h-0 overflow-y-auto custom-scrollbar [container-type:size]">
      <div className="short-rail:grid short-rail:grid-cols-[minmax(0,1fr)_auto]">
        {groups.map((group, gi) => (
          <div key={gi} className="mb-2 last:mb-0 min-w-0 short-rail:mb-0">
            <div className="px-4 mb-1 short-rail:px-1 text-xs uppercase tracking-wider text-white/60 font-minecraft">
              {t(group.labelKey)}
            </div>
            <div className="px-2 short-rail:px-0">
              {group.items.map((item) => {
                const active = item.key === activeNavItem;
                return (
                  <NavButton
                    key={item.key}
                    active={active}
                    icon={item.icon}
                    label={t(item.labelKey)}
                    count={item.count}
                    onClick={() => onNavChange(item.key)}
                  />
                );
              })}
            </div>
          </div>
        ))}
      </div>
    </nav>
  );
}

interface NavButtonProps {
  icon: string;
  label: string;
  count?: number;
  active?: boolean;
  onClick: () => void;
}

const NavButton: React.FC<NavButtonProps> = ({ icon, label, count, active, onClick }) => (
  <button
    onClick={onClick}
    title={label}
    className={`w-full flex items-center gap-3 px-3 short-rail:gap-1.5 short-rail:px-1 py-[2px] tight-rail:py-0 short-rail:py-[2px] rounded text-left transition-colors border ${
      active
        ? "bg-white/10 text-white border-white/20"
        : "text-white/60 hover:text-white hover:bg-white/5 border-transparent"
    }`}
  >
    <Icon icon={icon} className="w-4 h-4 flex-shrink-0" />
    <span className="flex-1 font-minecraft text-sm short-rail:text-xs uppercase tracking-wide truncate">{label}</span>
    {typeof count === "number" && count > 0 && (
      <span className="text-xs font-minecraft text-white/45 tabular-nums">{count}</span>
    )}
  </button>
);
