import { setRequestLocale } from "next-intl/server";

import { PrivacyPage } from "@/components/site/privacy-page";
import { pageMetadata } from "@/lib/metadata";

export const dynamic = "force-static";

export function generateMetadata() {
  return pageMetadata("en", "/privacy");
}

export default function Page() {
  setRequestLocale("en");
  return <PrivacyPage locale="en" />;
}
