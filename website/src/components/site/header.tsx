import { faGithub } from "@fortawesome/free-brands-svg-icons";
import { useTranslations } from "next-intl";

import { Button } from "@/components/ui/button";
import { localizedPath, type Locale } from "@/i18n/config";
import { CLI_URL, DOCS_URL, GITHUB_URL, ROADMAP_URL, SPECIFICATION_URL, type PagePath } from "@/lib/site";
import { Icon } from "./icon";
import { LanguageMenu } from "./language-menu";
import { Lockup } from "./logo";
import { MainMenu } from "./main-menu";
import type { MenuGroup, MenuLink } from "./menu-links";
import { MobileBar } from "./mobile-bar";
import { ThemeMenu } from "./theme-menu";
import { WithTooltip } from "./with-tooltip";

export function Header({ locale, path }: { locale: Locale; path: PagePath }) {
  const t = useTranslations("nav");
  const hero = useTranslations("hero");
  const home = localizedPath(locale, "/");
  const link = (id: MenuLink["id"], href: string): MenuLink => ({
    id,
    href,
    title: t(`links.${id}.title`),
    body: t(`links.${id}.body`),
  });
  const groups: MenuGroup[] = [
    {
      id: "explore",
      label: t("explore"),
      links: (["agents", "reads", "edits", "vision", "compare", "status"] as const).map((id) => link(id, `${home}#${id}`)),
    },
    {
      id: "resources",
      label: t("resources"),
      links: [
        link("guide", DOCS_URL),
        link("cli", CLI_URL),
        link("roadmap", ROADMAP_URL),
        link("spec", SPECIFICATION_URL),
      ],
    },
  ];
  const questions = { label: t("questions"), href: `${home}#faq` };

  const themeNames = { light: t("light"), dark: t("dark"), system: t("system") };

  return (
    <>
      <header className="sticky top-0 z-40 flex h-20 items-center gap-4 bg-background">
        <a
          href={home}
          aria-label={t("home")}
          data-press
          className="ml-2 cursor-pointer rounded-lg outline-none transition-transform duration-150 ease-in-out focus-visible:ring-[3px] focus-visible:ring-ring active:scale-[0.97] sm:ml-4"
        >
          <Lockup className="h-12 w-auto" />
        </a>
        <MainMenu groups={groups} questions={questions} label={t("menu")} />
        <div className="ml-auto flex items-center gap-1 rounded-full border bg-card p-1">
          <div className="hidden items-center gap-1 md:flex">
            <LanguageMenu locale={locale} path={path} label={t("language")} />
            <ThemeMenu label={t("theme")} names={themeNames} />
          </div>
          <WithTooltip label="GitHub">
            <Button asChild variant="ghost" size="icon" className="active:scale-95">
              <a href={GITHUB_URL} aria-label="GitHub" data-event="github_click">
                <Icon icon={faGithub} className="size-5" />
              </a>
            </Button>
          </WithTooltip>
        </div>
      </header>
      <MobileBar
        locale={locale}
        path={path}
        groups={groups}
        questions={questions}
        tryLink={{ label: hero("try"), href: `${home}#try` }}
        labels={{ menu: t("menu"), settings: t("settings"), language: t("language"), theme: t("theme") }}
        themeNames={themeNames}
      />
    </>
  );
}
