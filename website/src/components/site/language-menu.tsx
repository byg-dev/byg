"use client";

import { faCheck, faGlobe } from "@fortawesome/pro-regular-svg-icons";

import { Button } from "@/components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { localeNames, locales, localizedPath, type Locale } from "@/i18n/config";
import type { PagePath } from "@/lib/site";
import { Icon } from "./icon";

export function LanguageMenu({ locale, path, label }: { locale: Locale; path: PagePath; label: string }) {
  return (
    <DropdownMenu modal={false}>
      <DropdownMenuTrigger asChild>
        <Button
          variant="ghost"
          aria-label={`${label}: ${localeNames[locale]}`}
          className="aria-expanded:bg-accent"
        >
          <Icon icon={faGlobe} />
          {localeNames[locale]}
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" sideOffset={12} className="min-w-44">
        {locales.map((item) => (
          <DropdownMenuItem key={item} asChild>
            <a
              href={localizedPath(item, path)}
              hrefLang={item}
              lang={item}
              aria-current={item === locale ? "page" : undefined}
              className="aria-[current=page]:font-medium"
            >
              {localeNames[item]}
              {item === locale ? <Icon icon={faCheck} className="ml-auto text-foreground" /> : null}
            </a>
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
