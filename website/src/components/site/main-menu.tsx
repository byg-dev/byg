"use client";

import {
  NavigationMenu,
  NavigationMenuContent,
  NavigationMenuItem,
  NavigationMenuLink,
  NavigationMenuList,
  NavigationMenuTrigger,
  navigationMenuTriggerStyle,
} from "@/components/ui/navigation-menu";
import { MenuLinkContent } from "./menu-link-content";
import type { MenuGroup } from "./menu-links";

/** Flyout menus, from tablets and up. Phones get the bottom bar. */
export function MainMenu({
  groups,
  questions,
  label,
}: {
  groups: MenuGroup[];
  questions: { label: string; href: string };
  label: string;
}) {
  return (
    <NavigationMenu aria-label={label} className="hidden md:flex">
      <NavigationMenuList>
        {groups.map((group) => (
          <NavigationMenuItem key={group.id} className="static">
            <NavigationMenuTrigger>{group.label}</NavigationMenuTrigger>
            <NavigationMenuContent>
              <ul className="grid w-[38rem] grid-cols-2 gap-1">
                {group.links.map((link) => (
                  <li key={link.id}>
                    <NavigationMenuLink asChild className="h-full flex-row items-center gap-3">
                      <a href={link.href}>
                        <MenuLinkContent link={link} />
                      </a>
                    </NavigationMenuLink>
                  </li>
                ))}
              </ul>
            </NavigationMenuContent>
          </NavigationMenuItem>
        ))}
        <NavigationMenuItem>
          <NavigationMenuLink asChild className={navigationMenuTriggerStyle()}>
            <a href={questions.href}>{questions.label}</a>
          </NavigationMenuLink>
        </NavigationMenuItem>
      </NavigationMenuList>
    </NavigationMenu>
  );
}
