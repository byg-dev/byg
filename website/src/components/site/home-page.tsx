import { faGithub } from "@fortawesome/free-brands-svg-icons";
import { faArrowRight, faCheck, faChevronDown } from "@fortawesome/pro-regular-svg-icons";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import samples from "@/content/samples.json";
import type { Locale } from "@/i18n/config";
import { FAQ_ITEMS, PLANNED_ITEMS, TODAY_ITEMS } from "@/lib/content";
import { DOCS_URL, GITHUB_URL, INSTALL_COMMANDS, ROADMAP_URL } from "@/lib/site";
import { cn } from "@/lib/utils";
import { AffectedGraph } from "./affected-graph";
import { BygSource, CodeWell, Prompt } from "./code";
import { CopyButton } from "./copy-button";
import { Icon } from "./icon";
import { JsonLd } from "./json-ld";
import { AnimatedMark } from "./logo";
import { PageShell } from "./page-shell";
import { Surface, SurfaceHeading } from "./surface";

const tabClass = "h-full cursor-pointer rounded-full px-4 transition-all duration-150 ease-in-out active:scale-[0.97]";
const panelClass = "mt-2 data-[state=inactive]:hidden";

export function HomePage({ locale }: { locale: Locale }) {
  return (
    <PageShell locale={locale} path="/">
      <JsonLd locale={locale} />
      <Hero />
      <Agents />
      <div className="grid gap-4 sm:gap-6 lg:grid-cols-2">
        <ReadsClearly />
        <SmallEdits />
      </div>
      <Status />
      <Start />
      <Faq />
    </PageShell>
  );
}

function Hero() {
  const t = useTranslations("hero");
  return (
    <Surface className="grid items-center gap-12 py-12 sm:py-20 md:grid-cols-[minmax(0,1fr)_auto] lg:px-16 lg:py-28">
      <div>
        <h1 className="text-5xl font-bold tracking-[-0.045em] text-balance sm:text-6xl lg:text-7xl">
          {t("title")}
        </h1>
        <p className="mt-5 max-w-md text-lg leading-relaxed text-pretty text-muted-foreground sm:text-xl">
          {t("body")}
        </p>
        <div className="mt-8 flex flex-wrap gap-3">
          <Button asChild variant="brand" size="xl">
            <a href="#try" data-event="try_byg_click">
              {t("try")}
            </a>
          </Button>
          <Button asChild variant="outline" size="xl">
            <a href={GITHUB_URL} data-event="github_click">
              <Icon icon={faGithub} className="size-5" />
              {t("github")}
            </a>
          </Button>
        </div>
      </div>
      <AnimatedMark className="order-first h-32 w-auto justify-self-start sm:h-44 md:order-none md:h-64 lg:h-80" />
    </Surface>
  );
}

function Agents() {
  const t = useTranslations("agents");
  const { error } = samples;
  return (
    <Surface aria-labelledby="agents" className="grid gap-8 lg:grid-cols-2 lg:gap-12">
      <div className="flex min-w-0 flex-col gap-8">
        <SurfaceHeading id="agents" title={t("title")} body={t("body")} />
        <CodeWell label={t("source")} className="mt-auto">
          {error.context.map((line, index) => {
            const number = error.line - 1 + index;
            return (
              <span key={number} className={cn("block", number === error.line && "font-semibold text-foreground")}>
                <span className="mr-4 font-normal text-muted-foreground select-none">{number}</span>
                {line.trim()}
              </span>
            );
          })}
        </CodeWell>
      </div>
      <Tabs defaultValue="json" className="min-w-0 gap-0">
        <TabsList aria-label={t("tabs")} className="h-11! rounded-full p-1">
          <TabsTrigger value="json" className={tabClass}>
            {t("json")}
          </TabsTrigger>
          <TabsTrigger value="terminal" className={tabClass}>
            {t("terminal")}
          </TabsTrigger>
        </TabsList>
        {/* Both panels stay in the HTML, so search engines and agents see them. */}
        <TabsContent value="terminal" forceMount tabIndex={-1} className={panelClass}>
          <CodeWell label={t("terminal")} className="lg:min-h-96">
            <Prompt>byg check tickets.byg</Prompt>
            <span className="mt-2 block whitespace-pre-wrap">{error.terminal}</span>
          </CodeWell>
        </TabsContent>
        <TabsContent value="json" forceMount tabIndex={-1} className={panelClass}>
          <CodeWell label={t("json")} className="lg:min-h-96">
            <Prompt>byg check tickets.byg --json | jq .diagnostics</Prompt>
            <span className="mt-2 block break-words whitespace-pre-wrap">{error.json}</span>
          </CodeWell>
        </TabsContent>
      </Tabs>
    </Surface>
  );
}

function ReadsClearly() {
  const t = useTranslations("reads");
  return (
    <Surface aria-labelledby="reads" className="flex flex-col gap-8">
      <SurfaceHeading id="reads" title={t("title")} body={t("body")} />
      <div className="mt-auto">
        <CodeWell label={t("title")}>
          <BygSource code={samples.hold} />
        </CodeWell>
        <dl className="mt-4 grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
          <dt className="font-mono text-[13px] font-semibold">require</dt>
          <dd className="text-muted-foreground">{t("require")}</dd>
          <dt className="font-mono text-[13px] font-semibold">ensure</dt>
          <dd className="text-muted-foreground">{t("ensure")}</dd>
        </dl>
      </div>
    </Surface>
  );
}

function SmallEdits() {
  const t = useTranslations("edits");
  return (
    <Surface aria-labelledby="edits" className="flex flex-col gap-8">
      <SurfaceHeading id="edits" title={t("title")} body={t("body")} />
      <div className="mt-auto">
        <AffectedGraph />
      </div>
    </Surface>
  );
}

function Status() {
  const t = useTranslations("status");
  return (
    <Surface aria-labelledby="status">
      <SurfaceHeading id="status" title={t("title")} body={t("body")} />
      <div className="mt-10 grid gap-8 md:grid-cols-2 md:gap-0 md:divide-x">
        <div className="md:pr-10">
          <h3 className="text-base font-semibold">{t("today")}</h3>
          <ul className="mt-4 space-y-3">
            {TODAY_ITEMS.map((item) => (
              <li key={item} className="flex gap-3 leading-6">
                <Icon icon={faCheck} className="mt-1" />
                {t(`todayItems.${item}`)}
              </li>
            ))}
          </ul>
        </div>
        <div className="border-t pt-8 md:border-t-0 md:pt-0 md:pl-10">
          <h3 className="text-base font-semibold">{t("planned")}</h3>
          <ul className="mt-4 space-y-3 text-muted-foreground">
            {PLANNED_ITEMS.map((item) => (
              <li key={item} className="leading-6">
                {t(`plannedItems.${item}`)}
              </li>
            ))}
          </ul>
          <TextLink href={ROADMAP_URL}>{t("roadmap")}</TextLink>
        </div>
      </div>
    </Surface>
  );
}

function Start() {
  const t = useTranslations("start");
  const code = useTranslations("code");
  return (
    <Surface id="try" aria-labelledby="start" className="grid gap-8 lg:grid-cols-2 lg:gap-12">
      <div>
        <SurfaceHeading id="start" title={t("title")} body={t("body")} />
        <TextLink href={DOCS_URL}>{t("guide")}</TextLink>
      </div>
      <CodeWell
        label={t("title")}
        action={
          <CopyButton
            text={INSTALL_COMMANDS}
            event="copy_install"
            copyLabel={code("copy")}
            copiedLabel={code("copied")}
          />
        }
      >
        {INSTALL_COMMANDS.split("\n").map((line) => (
          <Prompt key={line}>{line}</Prompt>
        ))}
      </CodeWell>
    </Surface>
  );
}

function Faq() {
  const t = useTranslations("faq");
  return (
    <section aria-labelledby="faq" className="px-6 pt-12 sm:px-10 sm:pt-16">
      <h2 id="faq" className="text-2xl font-semibold tracking-tight sm:text-3xl">
        {t("title")}
      </h2>
      <div className="mt-6 divide-y divide-border-strong">
        {FAQ_ITEMS.map((item) => (
          <details key={item} className="group">
            <summary data-press className="flex cursor-pointer list-none items-center justify-between gap-4 rounded-lg py-5 font-medium outline-none transition-transform duration-150 ease-in-out active:scale-[0.99] focus-visible:ring-[3px] focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
              {t(`items.${item}.q`)}
              <Icon
                icon={faChevronDown}
                className="text-muted-foreground transition-transform duration-150 group-open:rotate-180"
              />
            </summary>
            <p className="max-w-2xl pb-6 leading-relaxed text-pretty text-muted-foreground">
              {t(`items.${item}.a`)}
            </p>
          </details>
        ))}
      </div>
    </section>
  );
}

function TextLink({ href, children }: { href: string; children: string }) {
  return (
    <a
      href={href}
      data-press
      className="mt-6 inline-flex cursor-pointer items-center gap-2 rounded-lg font-medium text-brand-text outline-none transition-transform duration-150 ease-in-out hover:underline focus-visible:ring-[3px] focus-visible:ring-ring active:scale-[0.97]"
    >
      {children}
      <Icon icon={faArrowRight} className="size-3.5" />
    </a>
  );
}
