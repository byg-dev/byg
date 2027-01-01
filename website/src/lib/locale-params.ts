import { notFound } from "next/navigation";

import { defaultLocale, isLocale, type Locale } from "@/i18n/config";

export type LocaleParams = { params: Promise<{ locale: string }> };

/** The language in the URL. English has no prefix, so /en isn't a page. */
export async function prefixedLocale(params: LocaleParams["params"]): Promise<Locale> {
  const { locale } = await params;
  if (!isLocale(locale) || locale === defaultLocale) notFound();
  return locale;
}
