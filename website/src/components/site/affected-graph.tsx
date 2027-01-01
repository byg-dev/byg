import { faRotateRight } from "@fortawesome/pro-regular-svg-icons";
import { useTranslations } from "next-intl";

import samples from "@/content/samples.json";
import { cn } from "@/lib/utils";
import { Icon } from "./icon";

/** What `byg inspect affected hold` reports for the sample program. */
export function AffectedGraph() {
  const t = useTranslations("edits");
  const { tests, others, unaffected } = samples.affected;
  const dependants = [
    ...tests.map((name) => ({ name, isTest: true })),
    ...others.map((name) => ({ name, isTest: false })),
  ];

  return (
    <div className="rounded-xl bg-muted p-4 sm:p-5">
      <div className="flex items-center justify-between gap-3">
        <span translate="no" className="font-mono text-[13px] font-semibold">
          hold
        </span>
        <span className="text-sm text-muted-foreground">{t("edited")}</span>
      </div>
      <ul className="ml-1 sm:ml-3">
        {dependants.map(({ name, isTest }, index) => (
          <li key={name} className="relative flex items-center justify-between gap-3 pt-4 pl-6 sm:pl-7">
            <span
              aria-hidden
              className={cn(
                "absolute top-0 left-0 w-3.5 rounded-bl-lg sm:w-4 border-b border-l",
                isTest ? "border-brand" : "border-muted-foreground/40",
                "h-[calc(50%+0.5rem)]",
              )}
            />
            {index < dependants.length - 1 ? (
              <span
                aria-hidden
                className={cn(
                  "absolute bottom-0 left-0 h-1/2 border-l",
                  dependants[index + 1]?.isTest ? "border-brand" : "border-muted-foreground/40",
                )}
              />
            ) : null}
            <span translate="no" className={cn("truncate font-mono text-[13px]", isTest && "font-semibold text-brand-text")}>
              {name}
            </span>
            <span
              className={cn(
                "flex shrink-0 items-center gap-2 text-sm",
                isTest ? "font-medium text-brand-text" : "text-muted-foreground",
              )}
            >
              {isTest ? <Icon icon={faRotateRight} className="hidden size-3.5 sm:block" /> : null}
              {isTest ? t("runAgain") : t("affected")}
            </span>
          </li>
        ))}
      </ul>
      <ul className="mt-4 border-t border-border-strong pt-4">
        {unaffected.map((name) => (
          <li key={name} className="flex items-center justify-between gap-3 text-muted-foreground">
            <span translate="no" className="truncate font-mono text-[13px]">
              {name}
            </span>
            <span className="shrink-0 text-sm">{t("unaffected")}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}
