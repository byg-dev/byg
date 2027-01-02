import { faGithub } from "@fortawesome/free-brands-svg-icons";
import {
  faArrowRight,
  faChevronDown,
  faFileCode,
  faMicrochip,
  faRocketLaunch,
} from "@fortawesome/pro-regular-svg-icons";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import samples from "@/content/samples.json";
import type { Locale } from "@/i18n/config";
import { FAQ_ITEMS, VISION_ITEMS } from "@/lib/content";
import { DOCS_URL, GITHUB_URL, INSTALL_COMMANDS, ROADMAP_URL, SPECIFICATION_URL } from "@/lib/site";
import { cn } from "@/lib/utils";
import { AffectedGraph } from "./affected-graph";
import { CodeWell, Prompt } from "./code";
import { CompareMatrix } from "./compare-matrix";
import { CopyButton } from "./copy-button";
import { Icon } from "./icon";
import { JsonLd } from "./json-ld";
import { PageShell } from "./page-shell";
import { Reservation } from "./reservation";
import { StatusMatrix } from "./status-matrix";
import { Surface, SurfaceHeading } from "./surface";

const tabClass = "h-full cursor-pointer rounded-full px-4 transition-all duration-150 ease-in-out active:scale-[0.97]";
const panelClass = "mt-2 flex-1 data-[state=inactive]:hidden";

const tileClass = "flex flex-col gap-8 sm:p-8";

export function HomePage({ locale }: { locale: Locale }) {
  return (
    <PageShell locale={locale} path="/">
      <JsonLd locale={locale} />
      <Hero />
      <Reservation />
      <div className="grid gap-4 sm:gap-6 lg:grid-cols-3">
        <Agents />
        <Native />
        <Tests />
        <SmallEdits />
        <OpenSource />
      </div>
      <Vision />
      <Compare />
      <Status />
      <Start />
      <Faq />
    </PageShell>
  );
}

function Hero() {
  const t = useTranslations("hero");
  return (
    <section className="flex flex-col items-center px-2 pt-12 pb-10 text-center sm:pt-20 sm:pb-14">
      <h1 className="text-6xl leading-[0.95] font-bold tracking-[-0.05em] text-balance sm:text-8xl lg:text-9xl">
        {t("title")}
      </h1>
      <p className="mt-6 max-w-xl text-lg leading-relaxed text-balance text-muted-foreground sm:text-xl">{t("body")}</p>
      <div className="mt-8 flex flex-wrap justify-center gap-3">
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
    </section>
  );
}

function Agents() {
  const t = useTranslations("agents");
  const { error } = samples;
  return (
    <Surface aria-labelledby="agents" className={cn(tileClass, "lg:col-span-2 lg:row-span-2")}>
      <SurfaceHeading id="agents" title={t("title")} body={t("body")} />
      <Tabs defaultValue="json" className="min-w-0 flex-1 gap-0">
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
          <CodeWell label={t("terminal")} className="h-full">
            <Prompt>byg check tickets.byg</Prompt>
            <span className="mt-2 block whitespace-pre-wrap">{error.terminal}</span>
          </CodeWell>
        </TabsContent>
        <TabsContent value="json" forceMount tabIndex={-1} className={panelClass}>
          <CodeWell label={t("json")} className="h-full">
            <Prompt>byg check tickets.byg --json</Prompt>
            <span className="mt-2 block break-words whitespace-pre-wrap">{error.json}</span>
          </CodeWell>
        </TabsContent>
      </Tabs>
    </Surface>
  );
}

function Native() {
  const t = useTranslations("native");
  const steps = [
    { icon: faFileCode, label: t("source") },
    { icon: faMicrochip, label: "LLVM" },
    { icon: faRocketLaunch, label: t("program") },
  ];
  return (
    <Surface aria-labelledby="native" className={tileClass}>
      <SurfaceHeading id="native" title={t("title")} body={t("body")} />
      <ol className="relative mt-auto grid grid-cols-3 gap-2">
        <li aria-hidden className="absolute inset-x-[16.6%] top-7 border-t border-border-strong" />
        {steps.map(({ icon, label }, index) => (
          <li key={label} className="relative flex flex-col items-center gap-3 text-center text-sm font-medium">
            <span
              className={cn(
                "flex size-14 items-center justify-center rounded-full",
                index === steps.length - 1 ? "bg-brand-solid text-white" : "bg-muted",
              )}
            >
              <Icon icon={icon} className="size-5" />
            </span>
            {label}
          </li>
        ))}
      </ol>
    </Surface>
  );
}

function Tests() {
  const t = useTranslations("tests");
  const ways = [
    { command: "byg test", label: t("interpreter") },
    { command: "byg test --native", label: t("native") },
  ];
  return (
    <Surface aria-labelledby="tests" className={tileClass}>
      <SurfaceHeading id="tests" title={t("title")} body={t("body")} />
      <ul className="mt-auto divide-y divide-border-strong rounded-xl bg-muted px-4">
        {ways.map(({ command, label }) => (
          <li key={command} className="flex flex-wrap items-center justify-between gap-x-3 py-3">
            <code translate="no" className="font-mono text-[13px] font-semibold">
              {command}
            </code>
            <span className="text-sm text-muted-foreground">{label}</span>
          </li>
        ))}
      </ul>
    </Surface>
  );
}

function SmallEdits() {
  const t = useTranslations("edits");
  return (
    <Surface
      aria-labelledby="edits"
      className="grid gap-8 sm:p-8 lg:col-span-2 lg:grid-cols-[2fr_3fr] lg:items-center"
    >
      <SurfaceHeading id="edits" title={t("title")} body={t("body")} />
      <AffectedGraph />
    </Surface>
  );
}

function OpenSource() {
  const t = useTranslations("open");
  return (
    <Surface aria-labelledby="open" className={tileClass}>
      <SurfaceHeading id="open" title={t("title")} body={t("body")} />
      <div className="mt-auto flex items-end justify-between gap-4">
        <TextLink href={GITHUB_URL} event="github_click">
          {t("link")}
        </TextLink>
        <Icon icon={faGithub} className="size-16" />
      </div>
    </Surface>
  );
}

function Vision() {
  const t = useTranslations("vision");
  return (
    <Surface aria-labelledby="vision">
      <h2 id="vision" className="text-base font-semibold text-brand-text">
        {t("title")}
      </h2>
      <p className="mt-4 max-w-4xl text-3xl leading-tight font-semibold tracking-tight text-balance sm:text-5xl sm:leading-[1.1]">
        {t("lead")}
      </p>
      <ul className="mt-10 grid gap-6 border-t pt-8 sm:mt-14 md:grid-cols-3 md:gap-10">
        {VISION_ITEMS.map((item) => (
          <li key={item}>
            <h3 className="font-semibold">{t(`items.${item}.title`)}</h3>
            <p className="mt-2 leading-relaxed text-pretty text-muted-foreground">{t(`items.${item}.body`)}</p>
          </li>
        ))}
      </ul>
      <div className="mt-8">
        <TextLink href={SPECIFICATION_URL}>{t("link")}</TextLink>
      </div>
    </Surface>
  );
}

function Compare() {
  const t = useTranslations("compare");
  return (
    <Surface aria-labelledby="compare">
      <SurfaceHeading id="compare" title={t("title")} body={t("body")} />
      <CompareMatrix />
      <p className="mt-6 text-sm text-muted-foreground">{t("note")}</p>
    </Surface>
  );
}

function Status() {
  const t = useTranslations("status");
  return (
    <Surface aria-labelledby="status">
      <SurfaceHeading id="status" title={t("title")} body={t("body")} />
      <StatusMatrix />
      <div className="mt-6 flex flex-wrap items-center justify-between gap-x-6 gap-y-4">
        <p className="text-sm text-muted-foreground">{t("earlyNote")}</p>
        <TextLink href={ROADMAP_URL}>{t("roadmap")}</TextLink>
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
        <div className="mt-6">
          <TextLink href={DOCS_URL}>{t("guide")}</TextLink>
        </div>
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

function TextLink({ href, event, children }: { href: string; event?: string; children: string }) {
  return (
    <a
      href={href}
      data-event={event}
      data-press
      className="inline-flex cursor-pointer items-center gap-2 rounded-lg font-medium text-brand-text outline-none transition-transform duration-150 ease-in-out hover:underline focus-visible:ring-[3px] focus-visible:ring-ring active:scale-[0.97]"
    >
      {children}
      <Icon icon={faArrowRight} className="size-3.5" />
    </a>
  );
}
