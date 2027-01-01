import type { Viewport } from "next";
import { setRequestLocale } from "next-intl/server";
import type { ReactNode } from "react";

import { SiteDocument } from "@/components/site/document";
import { defaultLocale, locales } from "@/i18n/config";
import { prefixedLocale, type LocaleParams } from "@/lib/locale-params";
import { siteViewport } from "@/lib/viewport";

export const viewport: Viewport = siteViewport;
export const dynamicParams = false;

export function generateStaticParams() {
  return locales.filter((locale) => locale !== defaultLocale).map((locale) => ({ locale }));
}

export default async function LocaleLayout({ children, params }: LocaleParams & { children: ReactNode }) {
  const locale = await prefixedLocale(params);
  setRequestLocale(locale);
  return <SiteDocument locale={locale}>{children}</SiteDocument>;
}
