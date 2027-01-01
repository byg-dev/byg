import type { Metadata } from "next";
import { getTranslations } from "next-intl/server";

import { locales, openGraphLocales, type Locale } from "@/i18n/config";
import { absoluteUrl, SITE_URL, type PagePath } from "@/lib/site";

const namespaces = { "/": "meta", "/privacy": "privacyMeta" } as const;

/** Title, canonical, language links and sharing tags for one page. */
export async function pageMetadata(locale: Locale, path: PagePath): Promise<Metadata> {
  const t = await getTranslations({ locale, namespace: namespaces[path] });
  const url = absoluteUrl(locale, path);
  const title = t("title");
  const description = t("description");
  const image = { url: `/og/${locale}.png`, width: 1200, height: 630, alt: t("imageAlt") };

  return {
    metadataBase: new URL(SITE_URL),
    applicationName: "Byg",
    title,
    description,
    alternates: {
      canonical: url,
      languages: {
        ...Object.fromEntries(locales.map((l) => [l, absoluteUrl(l, path)])),
        "x-default": absoluteUrl("en", path),
      },
      types:
        path === "/"
          ? { "text/markdown": `${SITE_URL}${locale === "en" ? "" : `/${locale}`}/index.md` }
          : undefined,
    },
    openGraph: {
      type: "website",
      siteName: "Byg",
      url,
      title,
      description,
      locale: openGraphLocales[locale],
      alternateLocale: locales.filter((l) => l !== locale).map((l) => openGraphLocales[l]),
      images: [image],
    },
    twitter: { card: "summary_large_image", title, description, images: [image] },
    robots: {
      index: true,
      follow: true,
      googleBot: { index: true, follow: true, "max-image-preview": "large", "max-snippet": -1 },
    },
  };
}
