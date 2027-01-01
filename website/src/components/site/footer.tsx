import { useTranslations } from "next-intl";

import { localizedPath, type Locale } from "@/i18n/config";
import { LICENSE_URL, ROADMAP_URL, type PagePath } from "@/lib/site";
import { LanguageLinks } from "./language-links";

const linkClass =
  "inline-flex h-10 cursor-pointer items-center rounded-full px-3 text-sm text-muted-foreground outline-none transition-all duration-150 ease-in-out hover:text-foreground focus-visible:ring-[3px] focus-visible:ring-ring active:scale-[0.97]";

export function Footer({ locale, path }: { locale: Locale; path: PagePath }) {
  const t = useTranslations("footer");
  const nav = useTranslations("nav");
  return (
    <footer className="flex flex-wrap items-center justify-between gap-x-6 py-8 sm:px-3">
      <div className="flex flex-wrap items-center">
        <a href={ROADMAP_URL} data-press className={linkClass}>
          {t("roadmap")}
        </a>
        <a href={LICENSE_URL} data-press className={linkClass}>
          {t("license")}
        </a>
        <a href={localizedPath(locale, "/privacy")} data-press className={linkClass}>
          {t("privacy")}
        </a>
      </div>
      <LanguageLinks locale={locale} path={path} label={nav("language")} />
    </footer>
  );
}
