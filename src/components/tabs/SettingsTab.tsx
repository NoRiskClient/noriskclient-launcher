import { Fragment, useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { isMobile } from "../../lib/platform";
import { Icon } from "@iconify/react";
import { Button } from ".././ui/buttons/Button";
import type { LauncherConfig } from "../../types/launcherConfig";
import * as ConfigService from "../../services/launcher-config-service";
import { useThemeStore } from "../../store/useThemeStore";
import { useSettingsModalStore } from "../../store/settings-modal-store";
import { cn } from "../../lib/utils";
import { toast } from "react-hot-toast";
import { ActionButton } from ".././ui/ActionButton";
import { SettingsShell, useSettingsShellSearch } from ".././ui/settings/SettingsShell";
import { SearchWithFilters } from ".././ui/SearchWithFilters";
import { SettingsSearchContext } from ".././ui/settings/SettingsSearchContext";
import { openLauncherDirectory } from "../../services/tauri-service";
import { DebugSection, getDebugTabs } from "./DebugSection";
import { GeneralTab } from "./settings/GeneralTab";
import { SandboxTab } from "./settings/SandboxTab";
import { AppearanceTab } from "./settings/AppearanceTab";
import { AdvancedTab } from "./settings/AdvancedTab";
import { LegalTab } from "./settings/LegalTab";
import { ClipsTab } from "./settings/ClipsTab";
import { AdsTab, useAdSettings } from "./settings/AdsTab";
import { SettingsConfigProvider } from "./settings/settings-context";
import { useTranslation } from "react-i18next";
import { setDiscordState } from "../../utils/discordRpc";
import { parseErrorMessage } from "../../utils/error-utils";
import { useClipSettingsSync } from "../../hooks/useClipSettingsSync";
import { applyClipSettings } from "../../services/clip-service";
import { isMacOS, supportsClips } from "../../utils/platform";

type SettingsTabId = "general" | "appearance" | "clips" | "ads" | "sandbox" | "advanced" | "legal" | "debug";

const SETTINGS_TAB_IDS: SettingsTabId[] = [
  "general",
  "appearance",
  "clips",
  "ads",
  "sandbox",
  "advanced",
  "debug",
];

interface SettingsTabProps {
  onClose: () => void;
}

const applyChangedClips = async (before: LauncherConfig | null, saved: LauncherConfig) => {
  if (JSON.stringify(before?.clips) !== JSON.stringify(saved.clips)) {
    await applyClipSettings();
  }
};

const MOBILE_SETTINGS_TABS: SettingsTabId[] = ["general", "appearance", "legal"];

export function SettingsTab({ onClose }: SettingsTabProps) {
  const { t } = useTranslation();
  const [config, setConfig] = useState<LauncherConfig | null>(null);
  const [tempConfig, setTempConfig] = useState<LauncherConfig | null>(null);
  const [loading, setLoading] = useState<boolean>(true);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState<boolean>(false);
  useClipSettingsSync(config, saving);
  const requested = useSettingsModalStore.getState().tab;
  const [activeTab, setActiveTab] = useState<SettingsTabId>(() =>
    SETTINGS_TAB_IDS.includes(requested as SettingsTabId)
      ? (requested as SettingsTabId)
      : "general",
  );

  const onlyTab = useSettingsModalStore.getState().only
    ? (SETTINGS_TAB_IDS.includes(requested as SettingsTabId)
        ? (requested as SettingsTabId)
        : null)
    : null;

  const adSettingsAvailable = useAdSettings();
  const [activeSection, setActiveSection] = useState<string | null>(null);
  const search = useSettingsShellSearch();
  const sidebarQuery = search.query;

  useEffect(() => { setDiscordState("Configuring Settings"); }, []);



  const sectionDefs: Record<SettingsTabId, { id: string; label: string }[]> = {
    general: [
      { id: "language", label: t("settings.language") },
      { id: "accent", label: t("settings.accent_color.title") },
      { id: "behaviour", label: t("settings.sections.behaviour") },
      { id: "interface", label: t("settings.sections.interface") },
    ],
    appearance: [
      { id: "theme", label: t("settings.theme.title") },
      { id: "font", label: t("settings.font.title") },
      { id: "background", label: t("settings.background.title") },
      { id: "custom-background", label: t("settings.custom_background.title") },
    ],
    clips: supportsClips()
      ? [
          ...(isMacOS() ? [{ id: "clips-permissions", label: t("settings.clips.permissions.title") }] : []),
          { id: "clips-general", label: t("settings.clips.title") },
          { id: "clips-hotkeys", label: t("settings.clips.hotkeys.title") },
          { id: "clips-buffer", label: t("settings.clips.buffer.title") },
          { id: "clips-quality", label: t("settings.clips.quality.title") },
          { id: "clips-audio", label: t("settings.clips.audio.title") },
          { id: "clips-storage", label: t("settings.clips.storage.title") },
        ]
      : [],
    ads: [{ id: "ads", label: t("settings.sections.ads") }],
    sandbox: [{ id: "sandbox", label: t("sandbox.title") }],
    advanced: [
      { id: "login_cache", label: t("settings.sections.login_cache") },
      { id: "gamedir", label: t("settings.game_data_dir.title") },
      { id: "hooks", label: t("settings.hooks.title") },
    ],
    legal: [{ id: "legal", label: t("legal.title") }],
    debug: getDebugTabs(t),
  };

  const allTabs: {
    id: SettingsTabId;
    label: string;
    icon: string;
    beta?: boolean;
    children?: { id: string; label: string }[];
  }[] = [
    { id: "general", label: t("settings.tabs.general"), icon: "solar:settings-bold", children: sectionDefs.general },
    { id: "appearance", label: t("settings.tabs.appearance"), icon: "solar:palette-bold", children: sectionDefs.appearance },
    ...(supportsClips()
      ? [{ id: "clips" as const, label: t("settings.tabs.clips"), icon: "solar:videocamera-record-bold", children: sectionDefs.clips }]
      : []),
    ...(adSettingsAvailable
      ? [{ id: "ads" as const, label: t("settings.tabs.ads"), icon: "solar:shield-check-bold", children: sectionDefs.ads }]
      : []),
    ...(isMobile
      ? []
      : [{ id: "sandbox" as const, label: t("sandbox.title"), icon: "solar:shield-keyhole-bold", beta: true, children: sectionDefs.sandbox }]),
    { id: "advanced", label: t("settings.tabs.advanced"), icon: "solar:tuning-bold", children: sectionDefs.advanced },
    { id: "legal", label: t("legal.title"), icon: "solar:document-text-bold", children: sectionDefs.legal },
    { id: "debug", label: t("settings.tabs.debug"), icon: "solar:bug-bold", children: sectionDefs.debug },
  ];

  const tabConfig = onlyTab
    ? allTabs.filter((tab) => tab.id === onlyTab)
    : isMobile
      ? allTabs.filter((tab) => MOBILE_SETTINGS_TABS.includes(tab.id))
      : allTabs;

  const contentRef = useRef<HTMLDivElement>(null);
  const sidebarListRef = useRef<HTMLDivElement>(null);
  const autoSaveTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const pendingSaveRef = useRef<LauncherConfig | null>(null);
  const savedConfigRef = useRef<LauncherConfig | null>(null);
  const mountedRef = useRef(true);
  savedConfigRef.current = config;

  useEffect(() => {
    if (!activeSection) return;
    const el = sidebarListRef.current?.querySelector(`[data-section-id="${activeSection}"]`);
    el?.scrollIntoView({ block: "nearest" });
  }, [activeSection]);

  const spySuppressRef = useRef(false);
  const spyTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const scrollToSection = (id: string) => {
    const el = document.getElementById(`settings-section-${id}`);
    if (!el) return;
    spySuppressRef.current = true;
    setActiveSection(id);
    if (spyTimeoutRef.current) clearTimeout(spyTimeoutRef.current);
    spyTimeoutRef.current = setTimeout(() => {
      spySuppressRef.current = false;
    }, 500);
    el.scrollIntoView({ behavior: "smooth", block: "start" });
  };

  useEffect(() => {
    if (sidebarQuery) return;
    const root = contentRef.current;
    const defs = sectionDefs[activeTab];
    if (!root || !defs?.length) {
      setActiveSection(null);
      return;
    }
    const onScroll = () => {
      if (spySuppressRef.current) return;
      const rootTop = root.getBoundingClientRect().top;
      const line = 80;
      let current = defs[0].id;
      for (const d of defs) {
        const el = document.getElementById(`settings-section-${d.id}`);
        if (!el) continue;
        if (el.getBoundingClientRect().top - rootTop <= line) current = d.id;
      }
      setActiveSection(current);
    };
    onScroll();
    root.addEventListener("scroll", onScroll, { passive: true });
    return () => root.removeEventListener("scroll", onScroll);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeTab, sidebarQuery, config, tempConfig]);

  const isResettingRef = useRef<boolean>(false);
  const { accentColor } = useThemeStore();

  const loadConfig = useCallback(async () => {
    setLoading(true);
    setError(null); try {
      const loadedConfig = await ConfigService.getLauncherConfig();
      const configWithHooks = {
        ...loadedConfig,
        hooks: loadedConfig.hooks || {
          pre_launch: null,
          wrapper: null,
          post_exit: null,
        },
      };
      setConfig(configWithHooks);
      setTempConfig({ ...configWithHooks });
    } catch (err) {
      console.error("Failed to load launcher config:", err);
      setError(parseErrorMessage(err));
      setConfig(null);
      setTempConfig(null);
    } finally {
      setLoading(false);
    }
  }, []);

  const autoSaveConfig = useCallback(async (configToSave: LauncherConfig) => {
    if (isResettingRef.current) {
      return;
    }

    if (autoSaveTimeoutRef.current) {
      clearTimeout(autoSaveTimeoutRef.current);
    }

    pendingSaveRef.current = configToSave;
    autoSaveTimeoutRef.current = setTimeout(async () => {
      autoSaveTimeoutRef.current = null;
      pendingSaveRef.current = null;
      setSaving(true);
      try {
        const before = savedConfigRef.current;
        const updatedConfig =
          await ConfigService.setLauncherConfig(configToSave);
        if (!mountedRef.current) {
          await applyChangedClips(before, updatedConfig);
          return;
        }
        setConfig(updatedConfig);
        toast.success(t("settings.toast.auto_saved"), {
          duration: 2000,
          position: "top-right",
        });
      } catch (err) {
        console.error("Failed to auto-save configuration:", err);
        const errorMessage = parseErrorMessage(err);
        toast.error(t("settings.toast.auto_save_failed", { error: errorMessage }));
      } finally {
        setSaving(false);
      }
    }, 500);
  }, []);

  useEffect(() => {
    loadConfig();
  }, [loadConfig]);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      const pending = pendingSaveRef.current;
      if (!autoSaveTimeoutRef.current || !pending) return;
      clearTimeout(autoSaveTimeoutRef.current);
      autoSaveTimeoutRef.current = null;
      pendingSaveRef.current = null;
      const before = savedConfigRef.current;
      ConfigService.setLauncherConfig(pending)
        .then((saved) => applyChangedClips(before, saved))
        .catch((err) => console.error("Failed to save settings on close:", err));
    };
  }, []);

  useEffect(() => {
    if (
      tempConfig &&
      config &&
      JSON.stringify(config) !== JSON.stringify(tempConfig)
    ) {
      autoSaveConfig(tempConfig);
    }
  }, [tempConfig, config, autoSaveConfig]);

  const renderTabContent = (tab: SettingsTabId) => {
    if (loading) {
      return (
        <div className="flex items-center justify-center h-64">
          <div className="text-center">
            <Icon
              icon="svg-spinners:ring-resize"
              className="w-10 h-10 text-white/70 mx-auto mb-4"
            />
            <p className="text-base text-white/70 font-smallcaps">
              {t("settings.loading")}
            </p>
          </div>
        </div>
      );
    }

    if (error) {
      return (
        <div className="bg-red-900/30 border-2 border-red-700/50 rounded-lg p-6 my-4">
          <div className="flex items-start gap-3">
            <Icon
              icon="solar:danger-triangle-bold"
              className="w-8 h-8 text-red-400 flex-shrink-0 mt-1"
            />
            <div>
              <h3 className="text-base text-red-300 font-smallcaps mb-2">
                {t("settings.error.title")}
              </h3>
              <p className="text-sm text-red-200/80 font-smallcaps mb-4">
                {error}
              </p>
              <Button
                onClick={loadConfig}
                variant="secondary"
                size="sm"
                icon={<Icon icon="solar:refresh-bold" className="w-5 h-5" />}
              >
                {t("common.try_again")}
              </Button>
            </div>
          </div>
        </div>
      );
    }

    if (!config || !tempConfig) {
      return (
        <div className="text-center p-8">
          <p className="text-base text-white/70 font-smallcaps">
            {t("settings.error.no_config")}
          </p>
        </div>
      );
    }

    const bodyOf: Partial<Record<SettingsTabId, ReactNode>> = {
      general: <GeneralTab />,
      appearance: <AppearanceTab />,
      clips: <ClipsTab />,
      ads: <AdsTab />,
      sandbox: <SandboxTab />,
      advanced: <AdvancedTab />,
      legal: <LegalTab />,
    };

    if (tab === "debug") return <DebugSection />;
    return bodyOf[tab] ?? null;
  };

  return (
    <SettingsShell
      title={onlyTab ? tabConfig[0]?.label ?? t("nav.settings") : t("nav.settings")}
      titleIcon={onlyTab ? tabConfig[0]?.icon ?? "solar:settings-bold" : "solar:settings-bold"}
      onClose={onClose}
      headerActions={
        <ActionButton
          id="open-directory"
          label={t("settings.open_directory")}
          icon="solar:folder-bold"
          variant="highlight"
          tooltip={t("settings.open_directory.tooltip")}
          size="sm"
          onClick={async () => {
            try {
              await openLauncherDirectory();
            } catch (err) {
              console.error("Failed to open launcher directory:", err);
              toast.error(t("settings.open_directory.error", { error: parseErrorMessage(err) }));
            }
          }}
        />
      }
      tabs={tabConfig}
      activeTab={activeTab}
      onSelectTab={(id) => setActiveTab(id as SettingsTabId)}
      renderTabExtra={(tab) =>
        !sidebarQuery &&
        tab.children && (
          <div className="flex flex-col mt-1 ml-5 border-l border-white/10">
            {tab.children.map((child) => {
              const childActive = activeSection === child.id;
              return (
                <button
                  key={child.id}
                  data-section-id={child.id}
                  className={cn(
                    "w-full text-left pl-4 pr-2 py-1.5 -ml-px border-l-2 outline-none font-smallcaps text-base transition-[color,border-color] duration-150",
                    childActive
                      ? "text-white"
                      : "border-transparent text-white/40 hover:text-white/75",
                  )}
                  style={childActive ? { borderColor: accentColor.value } : undefined}
                  onClick={() => scrollToSection(child.id)}
                >
                  {child.label}
                </button>
              );
            })}
          </div>
        )
      }
      sidebarListRef={sidebarListRef}
      contentRef={contentRef}
      search={search}
      searchableTabs={onlyTab || !config || !tempConfig ? [] : ["general", "appearance", "ads", "advanced"]}
      renderTab={(id) => (
        <SettingsConfigProvider value={{ config, tempConfig, setTempConfig, saving }}>
          {renderTabContent(id as SettingsTabId)}
        </SettingsConfigProvider>
      )}
    />
  );
}