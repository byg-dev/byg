import { defaultLocale, locales } from "@/i18n/config";
import { prefixedLocale, type LocaleParams } from "@/lib/locale-params";
import { homeMarkdown } from "@/lib/markdown";

export const dynamic = "force-static";
export const dynamicParams = false;

export function generateStaticParams() {
  return locales.filter((locale) => locale !== defaultLocale).map((locale) => ({ locale }));
}

export async function GET(_request: Request, { params }: LocaleParams) {
  const locale = await prefixedLocale(params);
  return new Response(await homeMarkdown(locale), {
    headers: { "Content-Type": "text/markdown; charset=utf-8" },
  });
}
