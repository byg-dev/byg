"use client";

import type { IconDefinition } from "@fortawesome/fontawesome-svg-core";
import { faBookOpen, faCheck, faCompass, faSliders, faTerminal } from "@fortawesome/pro-regular-svg-icons";
import type { ComponentProps, ReactNode } from "react";

import { Drawer, DrawerClose, DrawerContent, DrawerTitle, DrawerTrigger } from "@/components/ui/drawer";
import { localeNames, locales, localizedPath, type Locale } from "@/i18n/config";
import type { PagePath } from "@/lib/site";
import { THEMES, writeTheme, type Theme } from "@/lib/theme";
import { cn } from "@/lib/utils";
import { Icon } from "./icon";
import { MenuLinkContent } from "./menu-link-content";
import type { MenuGroup } from "./menu-links";
import { themeIcons, useTheme } from "./theme-menu";

const groupIcons = { explore: faCompass, resources: faBookOpen };

const tabClass =
  "flex h-13 w-full cursor-pointer flex-col items-center justify-center gap-1 rounded-full text-[11px] leading-none font-medium text-muted-foreground outline-none transition-all duration-150 ease-in-out hover:text-foreground focus-visible:ring-[3px] focus-visible:ring-ring active:scale-95 aria-expanded:bg-accent aria-expanded:text-foreground";

const rowClass =
  "flex w-full cursor-pointer items-center gap-3 rounded-xl p-3 text-left text-sm outline-none transition-all duration-150 ease-in-out hover:bg-accent focus-visible:ring-[3px] focus-visible:ring-ring active:scale-[0.98]";

function TabContent({ icon, label }: { icon: IconDefinition; label: string }) {
  return (
    <>
      <Icon icon={icon} className="size-5" />
      {label}
    </>
  );
}

/** A tab that opens a modal sheet from the bottom. Swipe down to close it. */
function SheetTab({ icon, label, children }: { icon: IconDefinition; label: string; children: ReactNode }) {
  return (
    <Drawer>
      <DrawerTrigger data-press className={tabClass}>
        <TabContent icon={icon} label={label} />
      </DrawerTrigger>
      <DrawerContent aria-describedby={undefined}>
        <div className="px-3 pt-4 pb-[calc(1.5rem+env(safe-area-inset-bottom))]">
          <DrawerTitle className="px-3 pb-2 text-xl tracking-tight">{label}</DrawerTitle>
          {children}
        </div>
      </DrawerContent>
    </Drawer>
  );
}

function SettingsHeading(props: ComponentProps<"h3">) {
  return <h3 className="px-3 pt-4 pb-1 text-sm text-muted-foreground" {...props} />;
}

/** Floating bottom navigation on phones. */
export function MobileBar({
  locale,
  path,
  groups,
  questions,
  tryLink,
  labels,
  themeNames,
}: {
  locale: Locale;
  path: PagePath;
  groups: MenuGroup[];
  questions: { label: string; href: string };
  tryLink: { label: string; href: string };
  labels: { menu: string; settings: string; language: string; theme: string };
  themeNames: Record<Theme, string>;
}) {
  const theme = useTheme();
  return (
    <nav
      aria-label={labels.menu}
      className="fixed inset-x-4 bottom-[calc(0.75rem+env(safe-area-inset-bottom))] z-40 mx-auto max-w-sm rounded-full border border-border-strong bg-card p-1.5 md:hidden"
    >
      <ul className="grid grid-cols-4 gap-0.5">
        {groups.map((group) => (
          <li key={group.id}>
            <SheetTab icon={groupIcons[group.id]} label={group.label}>
              <ul>
                {group.links.map((link) => (
                  <li key={link.id}>
                    <DrawerClose asChild>
                      <a href={link.href} data-press className={rowClass}>
                        <MenuLinkContent link={link} />
                      </a>
                    </DrawerClose>
                  </li>
                ))}
              </ul>
              {group.id === "explore" ? (
                <DrawerClose asChild>
                  <a href={questions.href} data-press className={cn(rowClass, "mt-1 font-medium")}>
                    {questions.label}
                  </a>
                </DrawerClose>
              ) : null}
            </SheetTab>
          </li>
        ))}
        <li>
          <SheetTab icon={faSliders} label={labels.settings}>
            <SettingsHeading id="settings-language">{labels.language}</SettingsHeading>
            <ul aria-labelledby="settings-language">
              {locales.map((item) => (
                <li key={item}>
                  <a
                    href={localizedPath(item, path)}
                    hrefLang={item}
                    lang={item}
                    aria-current={item === locale ? "page" : undefined}
                    data-press
                    className={cn(rowClass, "aria-[current=page]:font-medium")}
                  >
                    {localeNames[item]}
                    {item === locale ? <Icon icon={faCheck} className="ml-auto" /> : null}
                  </a>
                </li>
              ))}
            </ul>
            <SettingsHeading id="settings-theme">{labels.theme}</SettingsHeading>
            <div role="group" aria-labelledby="settings-theme" className="mx-3 mt-1 grid grid-cols-3 gap-1 rounded-full bg-muted p-1">
              {THEMES.map((item) => (
                <button
                  key={item}
                  type="button"
                  aria-pressed={theme === item}
                  onClick={() => writeTheme(item)}
                  data-press
                  className="flex h-10 cursor-pointer items-center justify-center gap-2 rounded-full border border-transparent text-sm font-medium text-muted-foreground outline-none transition-all duration-150 ease-in-out focus-visible:ring-[3px] focus-visible:ring-ring active:scale-[0.97] aria-pressed:border-border aria-pressed:bg-card aria-pressed:text-foreground"
                >
                  <Icon icon={themeIcons[item]} />
                  {themeNames[item]}
                </button>
              ))}
            </div>
          </SheetTab>
        </li>
        <li>
          <a
            href={tryLink.href}
            data-press
            data-event="try_byg_click"
            className={cn(tabClass, "bg-primary text-primary-foreground hover:bg-primary/90 hover:text-primary-foreground")}
          >
            <TabContent icon={faTerminal} label={tryLink.label} />
          </a>
        </li>
      </ul>
    </nav>
  );
}
