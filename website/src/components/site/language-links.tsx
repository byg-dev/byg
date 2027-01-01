import { localeNames, locales, localizedPath, type Locale } from "@/i18n/config";
import type { PagePath } from "@/lib/site";
import { cn } from "@/lib/utils";

/** Plain links between the language versions, so crawlers can follow them too. */
export function LanguageLinks({
  locale,
  path,
  label,
  className,
}: {
  locale: Locale;
  path: PagePath;
  label: string;
  className?: string;
}) {
  return (
    <nav aria-label={label} className={cn("flex items-center", className)}>
      {locales.map((item) => (
        <a
          key={item}
          href={localizedPath(item, path)}
          hrefLang={item}
          lang={item}
          aria-current={item === locale ? "page" : undefined}
          data-press
          className="inline-flex h-10 cursor-pointer items-center rounded-full px-3 text-sm text-muted-foreground outline-none transition-all duration-150 ease-in-out hover:text-foreground focus-visible:ring-[3px] focus-visible:ring-ring active:scale-[0.97] aria-[current=page]:font-semibold aria-[current=page]:text-foreground"
        >
          {localeNames[item]}
        </a>
      ))}
    </nav>
  );
}
