// Tiny reactive i18n layer. English is the reference; other locales may be partial
// and fall back to English key by key.
import en, { type MessageKey } from "./locales/en";
import ru from "./locales/ru";
import uk from "./locales/uk";
import de from "./locales/de";
import fr from "./locales/fr";
import es from "./locales/es";
import pt from "./locales/pt";
import zh from "./locales/zh";
import ja from "./locales/ja";

export type { MessageKey };
export type Messages = Partial<Record<MessageKey, string>>;

export interface LanguageInfo { code: string; name: string }

/** Languages offered in Settings, written in their own language. */
export const LANGUAGES: LanguageInfo[] = [
  { code: "en", name: "English" },
  { code: "ru", name: "Русский" },
  { code: "uk", name: "Українська" },
  { code: "de", name: "Deutsch" },
  { code: "fr", name: "Français" },
  { code: "es", name: "Español" },
  { code: "pt", name: "Português" },
  { code: "zh", name: "中文" },
  { code: "ja", name: "日本語" },
];

const LOCALES: Record<string, Messages> = { en, ru, uk, de, fr, es, pt, zh, ja };

/** Belarusian and Kazakh speakers usually read Russian more comfortably than English. */
const FALLBACK_LANG: Record<string, string> = { be: "ru", kk: "ru", ky: "ru", uz: "ru", tg: "ru" };

export function resolveLanguage(code: string | null | undefined): string {
  if (!code) return "en";
  const base = code.toLowerCase().replace("_", "-").split(/[-.@]/)[0];
  if (LOCALES[base]) return base;
  return FALLBACK_LANG[base] ?? "en";
}

class I18n {
  /** Language actually used for strings. */
  lang = $state("en");
  /** Language the OS reports (normalized). */
  system = $state("en");

  /** `choice` = null means "follow the system language". */
  apply(choice: string | null, systemLanguage?: string) {
    if (systemLanguage) this.system = resolveLanguage(systemLanguage);
    this.lang = choice ? resolveLanguage(choice) : this.system;
    if (typeof document !== "undefined") document.documentElement.lang = this.lang;
  }

  get locale(): string {
    return this.lang === "zh" ? "zh-CN" : this.lang === "pt" ? "pt-BR" : this.lang;
  }
}

export const i18n = new I18n();

/** Translate `key`, replacing `{name}` placeholders with `params`. */
export function t(key: MessageKey, params?: Record<string, string | number>): string {
  const table = LOCALES[i18n.lang] ?? en;
  let s = table[key] ?? en[key] ?? key;
  if (params) {
    for (const [k, v] of Object.entries(params)) s = s.replaceAll(`{${k}}`, String(v));
  }
  return s;
}

/** Pick the best text from a `{ en, ru }`-style object coming from the catalog. */
export function localized(text: { en: string }): string {
  return (text as Record<string, string | null | undefined>)[i18n.lang] || text.en;
}

export function languageName(code: string): string {
  return LANGUAGES.find((l) => l.code === code)?.name ?? code;
}
