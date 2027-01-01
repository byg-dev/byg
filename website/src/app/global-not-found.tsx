import type { Metadata } from "next";
import { setRequestLocale, getTranslations } from "next-intl/server";

import { SiteDocument } from "@/components/site/document";
import { Button } from "@/components/ui/button";

export const metadata: Metadata = { title: "404 | Byg", robots: { index: false } };

// One 404 serves every address, so it can't know the visitor's language. It's in English.
export default async function GlobalNotFound() {
  setRequestLocale("en");
  const t = await getTranslations({ locale: "en", namespace: "notFound" });
  return (
    <SiteDocument locale="en">
      <main className="flex min-h-svh flex-col items-center justify-center gap-8 p-6 text-center">
        <h1 className="text-3xl font-semibold tracking-tight text-balance sm:text-4xl">{t("title")}</h1>
        <Button asChild variant="brand" size="xl">
          {/* A full load: this page has its own document. */}
          {/* eslint-disable-next-line @next/next/no-html-link-for-pages */}
          <a href="/">{t("back")}</a>
        </Button>
      </main>
    </SiteDocument>
  );
}
