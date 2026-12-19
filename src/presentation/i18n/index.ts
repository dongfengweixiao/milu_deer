import { locale, localeSettings } from "nsh";
import { availableLocales, setLocale, t } from "nsh/i18n";
import { syncLongbridgeTranslator } from "./longbridgeTranslator";

export type SupportedLocale = "zh-CN" | "en";
export type LanguageSetting = "system" | SupportedLocale;

export function normalizeLanguageSetting(
  raw: string | null | undefined,
): LanguageSetting {
  const cleaned = (raw ?? "").trim().toLowerCase();
  if (!cleaned || cleaned === "system" || cleaned === "auto") {
    return "system";
  }
  if (cleaned === "zh" || cleaned.startsWith("zh-")) {
    return "zh-CN";
  }
  if (cleaned === "en" || cleaned.startsWith("en-")) {
    return "en";
  }
  return "system";
}

export function resolveSystemLocale(): SupportedLocale {
  const langs = localeSettings().languages;
  for (const tag of langs) {
    const lower = tag.toLowerCase();
    if (lower === "zh" || lower.startsWith("zh-")) {
      return "zh-CN";
    }
    if (lower === "en" || lower.startsWith("en-")) {
      return "en";
    }
  }
  const current = locale().toLowerCase();
  return current === "zh" || current.startsWith("zh-") ? "zh-CN" : "en";
}

export function resolveEffectiveLocale(
  raw: string | null | undefined,
): SupportedLocale {
  const setting = normalizeLanguageSetting(raw);
  if (setting === "system") {
    return resolveSystemLocale();
  }
  return setting;
}

export function applyLanguagePreference(
  raw: string | null | undefined,
): SupportedLocale {
  const setting = normalizeLanguageSetting(raw);
  if (setting === "system") {
    setLocale(null);
    const resolved = resolveSystemLocale();
    syncLongbridgeTranslator(resolved);
    return resolved;
  }
  if (locale() !== setting) {
    setLocale(setting);
  }
  syncLongbridgeTranslator(setting);
  return setting;
}

export { availableLocales, setLocale, syncLongbridgeTranslator, t };
