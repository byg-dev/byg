import { Inter } from "next/font/google";
import { useTranslations } from "next-intl";
import type { ReactNode } from "react";

import { localizedPath, type Locale } from "@/i18n/config";
import { GA_MEASUREMENT_ID } from "@/lib/site";
import { THEME_SCRIPT } from "@/lib/theme";
import { Analytics } from "./analytics";
import "@/app/globals.css";

const inter = Inter({ variable: "--font-inter", subsets: ["latin"], display: "swap" });

/** The html and body shared by every language's root layout. */
export function SiteDocument({ locale, children }: { locale: Locale; children: ReactNode }) {
  const t = useTranslations("consent");
  return (
    <html lang={locale} className={inter.variable} suppressHydrationWarning>
      {/* The rule is for the Pages Router. Here, head holds the theme script. */}
      {/* eslint-disable-next-line @next/next/no-head-element */}
      <head>
        <script dangerouslySetInnerHTML={{ __html: THEME_SCRIPT }} />
      </head>
      <body>
        {children}
        {GA_MEASUREMENT_ID ? (
          <Analytics
            measurementId={GA_MEASUREMENT_ID}
            privacyHref={localizedPath(locale, "/privacy")}
            labels={{
              label: t("label"),
              body: t("body"),
              accept: t("accept"),
              decline: t("decline"),
              more: t("more"),
            }}
          />
        ) : null}
      </body>
    </html>
  );
}
