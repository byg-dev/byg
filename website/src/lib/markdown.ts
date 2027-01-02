import { getTranslations } from "next-intl/server";

import samples from "@/content/samples.json";
import { localeNames, locales, type Locale } from "@/i18n/config";
import { COMPARE_ITEMS, FAQ_ITEMS, LANGUAGES, RESERVATION_SOURCE, STAGES, STATUS_ITEMS, VISION_ITEMS } from "@/lib/content";
import {
  absoluteUrl,
  CLI_URL,
  DOCS_URL,
  GITHUB_URL,
  INSTALL_COMMANDS,
  LICENSE_URL,
  ROADMAP_URL,
  SITE_URL,
  SPECIFICATION_URL,
} from "@/lib/site";

function markdownUrl(locale: Locale): string {
  return `${SITE_URL}${locale === "en" ? "" : `/${locale}`}/index.md`;
}

function fence(language: string, code: string): string {
  return `\`\`\`${language}\n${code}\n\`\`\``;
}

/** The home page as Markdown, built from the same text the page shows. */
export async function homeMarkdown(locale: Locale): Promise<string> {
  const [meta, hero, agents, reads, native, tests, edits, open, vision, compare, status, start, faq, footer, markdown] = await Promise.all([
    getTranslations({ locale, namespace: "meta" }),
    getTranslations({ locale, namespace: "hero" }),
    getTranslations({ locale, namespace: "agents" }),
    getTranslations({ locale, namespace: "reads" }),
    getTranslations({ locale, namespace: "native" }),
    getTranslations({ locale, namespace: "tests" }),
    getTranslations({ locale, namespace: "edits" }),
    getTranslations({ locale, namespace: "open" }),
    getTranslations({ locale, namespace: "vision" }),
    getTranslations({ locale, namespace: "compare" }),
    getTranslations({ locale, namespace: "status" }),
    getTranslations({ locale, namespace: "start" }),
    getTranslations({ locale, namespace: "faq" }),
    getTranslations({ locale, namespace: "footer" }),
    getTranslations({ locale, namespace: "markdown" }),
  ]);
  const { error } = samples;

  const blocks = [
    `# ${meta("title")}`,
    `> ${meta("description")}`,
    `**${hero("title")}** ${hero("body")}`,

    `## ${reads("title")}`,
    reads("body"),
    `### ${markdown("exampleTitle")}`,
    reads("proposed"),
    fence("text", RESERVATION_SOURCE),

    `## ${agents("title")}`,
    agents("body"),
    `### ${markdown("errorTitle")}`,
    `#### ${agents("terminal")}`,
    fence("text", `$ byg check tickets.byg\n${error.terminal}`),
    `#### ${agents("json")}`,
    fence("sh", "byg check tickets.byg --json"),
    fence("json", error.json),

    `## ${edits("title")}`,
    edits("body"),

    `## ${native("title")}`,
    native("body"),

    `## ${tests("title")}`,
    tests("body"),

    `## ${open("title")}`,
    open("body"),

    `## ${vision("title")}`,
    vision("lead"),
    VISION_ITEMS.map((item) => `- **${vision(`items.${item}.title`)}**: ${vision(`items.${item}.body`)}`).join("\n"),

    `## ${compare("title")}`,
    compare("body"),
    [
      `| ${[compare("feature"), ...LANGUAGES].join(" | ")} |`,
      `| ${[compare("feature"), ...LANGUAGES].map(() => "---").join(" | ")} |`,
      ...COMPARE_ITEMS.map(
        ({ id, answers }) =>
          `| ${[compare(`items.${id}`), ...answers.map((answer) => compare(`answers.${answer}`))].join(" | ")} |`,
      ),
    ].join("\n"),
    compare("note"),

    `## ${status("title")}`,
    status("body"),
    status("earlyNote"),
    ...STAGES.flatMap((stage) => [
      `### ${status(`stages.${stage}`)}`,
      STATUS_ITEMS.filter((item) => item.stage === stage)
        .map(({ id }) => `- ${status(`items.${id}`)}`)
        .join("\n"),
    ]),

    `## ${start("title")}`,
    start("body"),
    fence("sh", INSTALL_COMMANDS),

    `## ${faq("title")}`,
    ...FAQ_ITEMS.flatMap((item) => [`### ${faq(`items.${item}.q`)}`, faq(`items.${item}.a`)]),

    `## ${markdown("links")}`,
    [
      `- [${markdown("source")}](${GITHUB_URL})`,
      `- [${markdown("guide")}](${DOCS_URL})`,
      `- [${footer("roadmap")}](${ROADMAP_URL})`,
      `- [${footer("license")}](${LICENSE_URL})`,
      ...locales
        .filter((other) => other !== locale)
        .map((other) => `- [${localeNames[other]}](${absoluteUrl(other, "/")})`),
    ].join("\n"),
  ];

  return `${blocks.join("\n\n")}\n`;
}

/** An index of the site for language models, following llmstxt.org. */
export function llmsText(): string {
  const pageLinks = locales
    .map((locale) => `- [Byg (${localeNames[locale]})](${markdownUrl(locale)})`)
    .join("\n");

  return `# Byg

> Byg is an open-source, native programming language for people and AI agents. Its rules read clearly, and its compiler gives both the same precise answers.

- Status: early experiment. The language can still change and it isn't ready for production.
- Service features (services, generated APIs, storage, events, workflows, packages, deployment) are planned. They aren't available.

## Pages

${pageLinks}

## Code and documentation

- [GitHub repository](${GITHUB_URL})
- [Guide](${DOCS_URL})
- [Command line](${CLI_URL})
- [Roadmap](${ROADMAP_URL})
- [Full specification](${SPECIFICATION_URL}): the original design, which describes more than what works today
`;
}
