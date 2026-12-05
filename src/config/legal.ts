export type LegalLocale = "de" | "en";

const WEBSITE = "https://norisk.gg";

export const LEGAL_DOCUMENT_URLS = {
  terms: { en: `${WEBSITE}/tos`, de: `${WEBSITE}/de/agbs` },
  privacy: { en: `${WEBSITE}/privacy`, de: `${WEBSITE}/de/datenschutzerklaerung` },
  licenses: { en: `${WEBSITE}/licenses`, de: `${WEBSITE}/de/lizenzen` },
  imprint: { en: `${WEBSITE}/imprint`, de: `${WEBSITE}/de/impressum` },
} satisfies Record<string, Record<LegalLocale, string>>;

export const legalLocale = (language: string | undefined): LegalLocale =>
  language?.startsWith("de") ? "de" : "en";

export const websiteUrl = (path: string, language: string | undefined): string =>
  `${WEBSITE}${legalLocale(language) === "de" ? "/de" : ""}${path}`;

export const legalDocumentUrl = (slug: string, locale: LegalLocale): string | undefined =>
  LEGAL_DOCUMENT_URLS[slug as keyof typeof LEGAL_DOCUMENT_URLS]?.[locale];

export const formatLegalDate = (timestamp: number, language: string): string =>
  new Date(timestamp).toLocaleDateString(language, { day: "2-digit", month: "2-digit", year: "numeric" });
