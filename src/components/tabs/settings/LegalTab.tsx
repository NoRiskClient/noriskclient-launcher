import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { Button } from "../../ui/buttons/Button";
import { SettingsSection } from "../../ui/settings/SettingsSection";
import { SettingRow } from "../../ui/settings/SettingRow";
import { openExternalUrl } from "../../../services/tauri-service";
import { LEGAL_DOCUMENT_URLS, legalLocale } from "../../../config/legal";
import { useSettingsKeywords } from "./settings-context";

const LINKS = [
  { slug: "terms", labelKey: "legal.link.terms", keywords: ["terms", "agb", "nutzungsbedingungen"] },
  { slug: "privacy", labelKey: "legal.link.privacy", keywords: ["privacy", "datenschutz"] },
  { slug: "imprint", labelKey: "legal.link.imprint", keywords: ["imprint", "impressum"] },
  { slug: "licenses", labelKey: "settings.licenses.title", keywords: ["license", "licenses", "lizenz", "lizenzen", "credits"] },
] as const;

export function LegalTab() {
  const { t, i18n } = useTranslation();
  const kw = useSettingsKeywords();
  const locale = legalLocale(i18n.language);

  return (
    <div className="space-y-6">
      <SettingsSection id="settings-section-legal" title={t("legal.title")} icon="solar:document-text-bold">
        {LINKS.map((link) => (
          <SettingRow key={link.slug} label={t(link.labelKey)} searchKeywords={kw(link.labelKey, ...link.keywords)}>
            <Button
              variant="ghost"
              size="sm"
              onClick={() => openExternalUrl(LEGAL_DOCUMENT_URLS[link.slug][locale])}
              icon={<Icon icon="solar:arrow-right-up-bold" className="w-5 h-5" />}
            >
              {t("legal.open")}
            </Button>
          </SettingRow>
        ))}
      </SettingsSection>
    </div>
  );
}
