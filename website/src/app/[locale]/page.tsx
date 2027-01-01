import { setRequestLocale } from "next-intl/server";

import { HomePage } from "@/components/site/home-page";
import { prefixedLocale, type LocaleParams } from "@/lib/locale-params";
import { pageMetadata } from "@/lib/metadata";

export const dynamic = "force-static";

export async function generateMetadata({ params }: LocaleParams) {
  return pageMetadata(await prefixedLocale(params), "/");
}

export default async function Page({ params }: LocaleParams) {
  const locale = await prefixedLocale(params);
  setRequestLocale(locale);
  return <HomePage locale={locale} />;
}
