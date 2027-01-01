"use client";

import { faDesktop, faMoon, faSunBright } from "@fortawesome/pro-regular-svg-icons";
import { useSyncExternalStore } from "react";

import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { readTheme, subscribeTheme, THEMES, writeTheme, type Theme } from "@/lib/theme";
import { Icon } from "./icon";
import { WithTooltip } from "./with-tooltip";

export const themeIcons = { light: faSunBright, dark: faMoon, system: faDesktop };

export function useTheme(): Theme {
  return useSyncExternalStore(subscribeTheme, readTheme, () => "system" as const);
}

export function ThemeMenu({ label, names }: { label: string; names: Record<Theme, string> }) {
  const theme = useTheme();
  return (
    <DropdownMenu modal={false}>
      <WithTooltip label={label}>
        <DropdownMenuTrigger asChild>
          <Button variant="ghost" size="icon" aria-label={label} className="active:scale-95 aria-expanded:bg-accent">
            <Icon icon={faSunBright} className="dark:hidden" />
            <Icon icon={faMoon} className="hidden dark:block" />
          </Button>
        </DropdownMenuTrigger>
      </WithTooltip>
      <DropdownMenuContent align="end" sideOffset={12} className="min-w-44">
        <DropdownMenuRadioGroup
          value={theme}
          onValueChange={(value) => {
            const next = THEMES.find((item) => item === value);
            if (next) writeTheme(next);
          }}
        >
          {THEMES.map((item) => (
            <DropdownMenuRadioItem key={item} value={item}>
              {names[item]}
              <Icon icon={themeIcons[item]} className="ml-auto text-muted-foreground" />
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
