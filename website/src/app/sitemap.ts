import type { MetadataRoute } from "next";

import { locales } from "@/i18n/config";
import { absoluteUrl, pages } from "@/lib/site";

export default function sitemap(): MetadataRoute.Sitemap {
  return pages.flatMap(({ path, lastModified }) => {
    const languages = {
      ...Object.fromEntries(locales.map((locale) => [locale, absoluteUrl(locale, path)])),
      "x-default": absoluteUrl("en", path),
    };
    return locales.map((locale) => ({
      url: absoluteUrl(locale, path),
      lastModified,
      alternates: { languages },
    }));
  });
}
