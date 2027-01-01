import type { Locale } from "@/i18n/config";
import { localizedPath } from "@/i18n/config";

export const SITE_URL = "https://byg.dev";
export const GITHUB_URL = "https://github.com/byg-dev/byg";
export const ROADMAP_URL = `${GITHUB_URL}/blob/main/ROADMAP.md`;
export const LICENSE_URL = `${GITHUB_URL}/blob/main/LICENSE`;
export const DOCS_URL = `${GITHUB_URL}/blob/main/bootstrap/README.md`;
export const CLI_URL = `${GITHUB_URL}/blob/main/docs/CLI.md`;
export const SPECIFICATION_URL = `${GITHUB_URL}/blob/main/docs/SPECIFICATION.md`;
export const ISSUES_URL = `${GITHUB_URL}/issues`;

/** Public GA4 measurement ID. Off in development. */
export const GA_MEASUREMENT_ID = process.env.NODE_ENV === "production" ? "G-EWYFRT1M4Q" : "";

/**
 * Every indexable page, and the day its content last really changed. The
 * sitemap, language links and tests all read this list.
 */
export const pages = [
  { path: "/", lastModified: "2027-01-01" },
  { path: "/privacy", lastModified: "2027-01-01" },
] as const;

export type PagePath = (typeof pages)[number]["path"];

export function absoluteUrl(locale: Locale, path: PagePath): string {
  return new URL(localizedPath(locale, path), SITE_URL).href;
}

export const INSTALL_COMMANDS = [
  "git clone https://github.com/byg-dev/byg.git",
  "cd byg",
  "cargo install --path bootstrap --locked",
  "byg run examples/hello.byg",
].join("\n");
