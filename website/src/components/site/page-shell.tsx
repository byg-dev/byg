import { useTranslations } from "next-intl";
import type { ReactNode } from "react";

import type { Locale } from "@/i18n/config";
import type { PagePath } from "@/lib/site";
import { Footer } from "./footer";
import { Header } from "./header";

export function PageShell({ locale, path, children }: { locale: Locale; path: PagePath; children: ReactNode }) {
  const t = useTranslations("nav");
  return (
    <>
      <a
        href="#content"
        data-press
        className="sr-only z-50 cursor-pointer rounded-full bg-primary px-5 py-3 text-sm font-medium text-primary-foreground transition-transform duration-150 ease-in-out active:scale-[0.97] focus:not-sr-only focus:fixed focus:top-4 focus:left-4"
      >
        {t("skip")}
      </a>
      <div className="mx-auto w-full max-w-6xl px-4 pb-[calc(5.5rem+env(safe-area-inset-bottom))] sm:px-6 md:pb-0">
        <Header locale={locale} path={path} />
        <main id="content" className="flex flex-col gap-4 sm:gap-6">
          {children}
        </main>
        <Footer locale={locale} path={path} />
      </div>
    </>
  );
}
