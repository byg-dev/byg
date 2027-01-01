export const locales = ["en", "da", "es"] as const;
export type Locale = (typeof locales)[number];

export const defaultLocale: Locale = "en";

/** Each language's own name, so people can find theirs. */
export const localeNames: Record<Locale, string> = {
  en: "English",
  da: "Dansk",
  es: "Español",
};

export const openGraphLocales: Record<Locale, string> = {
  en: "en_US",
  da: "da_DK",
  es: "es_ES",
};

export function isLocale(value: string | undefined): value is Locale {
  return locales.some((locale) => locale === value);
}

/** English is at the root; the other languages have a prefix. */
export function localizedPath(locale: Locale, path: "/" | `/${string}`): string {
  if (locale === defaultLocale) return path;
  return path === "/" ? `/${locale}` : `/${locale}${path}`;
}
