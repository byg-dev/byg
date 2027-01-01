import type { Viewport } from "next";
import { setRequestLocale } from "next-intl/server";
import type { ReactNode } from "react";

import { SiteDocument } from "@/components/site/document";
import { siteViewport } from "@/lib/viewport";

export const viewport: Viewport = siteViewport;

export default function EnglishLayout({ children }: { children: ReactNode }) {
  setRequestLocale("en");
  return <SiteDocument locale="en">{children}</SiteDocument>;
}
