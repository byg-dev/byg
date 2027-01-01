import { setRequestLocale } from "next-intl/server";

import { PrivacyPage } from "@/components/site/privacy-page";
import { prefixedLocale, type LocaleParams } from "@/lib/locale-params";
import { pageMetadata } from "@/lib/metadata";

export const dynamic = "force-static";

export async function generateMetadata({ params }: LocaleParams) {
  return pageMetadata(await prefixedLocale(params), "/privacy");
}

export default async function Page({ params }: LocaleParams) {
  const locale = await prefixedLocale(params);
  setRequestLocale(locale);
  return <PrivacyPage locale={locale} />;
}
