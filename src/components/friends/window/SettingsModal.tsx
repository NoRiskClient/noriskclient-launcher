import { useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useFriendsStore, type FriendsUser } from "../../../store/friends-store";
import { useVoiceStore } from "../../../store/voice-store";
import { toast } from "../../ui/GlobalToaster";
import { ToggleSwitch } from "../../ui/ToggleSwitch";
import { SettingRow } from "../../ui/settings/SettingRow";
import { SettingsSection } from "../../ui/settings/SettingsSection";
import { SettingsShell } from "../../ui/settings/SettingsShell";
import { translateApiError } from "../../../utils/nrc-error-translations";
import { FriendsUnavailable } from "./FriendsUnavailable";
import { PlayerAvatar } from "./PlayerAvatar";
import { StatusOptions } from "./SelfBar";
import { statusMeta } from "./status";
import { VoiceSettings } from "../../voice/VoiceSettings";

type PrivacyKey = keyof FriendsUser["privacy"];
type Tab = "status" | "privacy" | "voice";

const PRIVACY: { key: PrivacyKey; labelKey: string; descKey: string }[] = [
  { key: "showServer", labelKey: "friends.settings.show_server", descKey: "friends.settings.show_server_long" },
  { key: "allowRequests", labelKey: "friends.settings.allow_requests", descKey: "friends.settings.allow_requests_long" },
  { key: "allowServerInvites", labelKey: "friends.settings.server_invites", descKey: "friends.settings.server_invites_long" },
];

export function SettingsModal({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const currentUser = useFriendsStore((s) => s.currentUser);
  const updatePrivacySetting = useFriendsStore((s) => s.updatePrivacySetting);
  const callsEnabled = useVoiceStore((s) => s.view.enabled);
  const [saving, setSaving] = useState<PrivacyKey | null>(null);
  const [tab, setTab] = useState<Tab>("status");

  const tabs = [
    { id: "status", label: t("friends.settings.status"), icon: "solar:user-circle-bold" },
    { id: "privacy", label: t("friends.settings.privacy"), icon: "solar:shield-user-bold" },
    ...(callsEnabled ? [{ id: "voice", label: t("voice.settings.title"), icon: "solar:microphone-bold" }] : []),
  ];

  const toggle = async (key: PrivacyKey) => {
    if (!currentUser || saving) return;
    setSaving(key);
    try {
      await updatePrivacySetting(key, !currentUser.privacy[key]);
    } catch (e) {
      toast.error(translateApiError(e));
    } finally {
      setSaving(null);
    }
  };

  return (
    <SettingsShell
      title={t("common.settings")}
      onClose={onClose}
      className="h-[90vh] min-h-0"
      tabs={tabs}
      activeTab={tab}
      onSelectTab={(id) => setTab(id as Tab)}
      renderTab={(id) => {
        if (id === "voice") return <VoiceSettings />;
        if (!currentUser) return id === tab && <MissingUser />;
        return (
          <>
            {id === "status" && (
              <SettingsSection title={t("friends.settings.status")} icon="solar:user-circle-bold">
                <div className="flex items-center gap-4 py-3">
                  <PlayerAvatar
                    uuid={currentUser.uuid}
                    name={currentUser.username}
                    size={48}
                    status={currentUser.state}
                    ringColor="var(--fw-bg)"
                    self
                  />
                  <div className="min-w-0">
                    <p className="fw-title fw-ink truncate">{currentUser.username}</p>
                    <p className="fw-meta fw-faint">{t(statusMeta(currentUser.state, true).labelKey)}</p>
                  </div>
                </div>
                <StatusOptions current={currentUser.state} />
                <p className="font-minecraft text-xs text-white/50 mt-2">{t("friends.settings.status_hint")}</p>
              </SettingsSection>
            )}
            {id === "privacy" && (
              <SettingsSection title={t("friends.settings.privacy")} icon="solar:shield-user-bold">
                {PRIVACY.map((item) => (
                  <SettingRow key={item.key} label={t(item.labelKey)} description={t(item.descKey)}>
                    <ToggleSwitch
                      checked={currentUser.privacy[item.key]}
                      onChange={() => toggle(item.key)}
                      disabled={saving === item.key}
                      size="md"
                    />
                  </SettingRow>
                ))}
              </SettingsSection>
            )}
          </>
        );
      }}
    />
  );
}

function MissingUser() {
  const error = useFriendsStore((s) => s.currentUserError);
  const loadCurrentUser = useFriendsStore((s) => s.loadCurrentUser);
  const [retrying, setRetrying] = useState(false);

  const retry = async () => {
    setRetrying(true);
    await loadCurrentUser();
    setRetrying(false);
  };

  return (
    <div className="flex min-h-full items-center justify-center py-6">
      {error && !retrying ? (
        <FriendsUnavailable message={error} onRetry={() => void retry()} />
      ) : (
        <Icon icon="svg-spinners:ring-resize" className="h-6 w-6 text-white/60" />
      )}
    </div>
  );
}
