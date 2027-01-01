import { setRequestLocale } from "next-intl/server";

import { HomePage } from "@/components/site/home-page";
import { pageMetadata } from "@/lib/metadata";

export const dynamic = "force-static";

export function generateMetadata() {
  return pageMetadata("en", "/");
}

export default function Page() {
  setRequestLocale("en");
  return <HomePage locale="en" />;
}
