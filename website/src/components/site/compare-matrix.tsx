import { faCheck, faMinus } from "@fortawesome/pro-solid-svg-icons";
import { useTranslations } from "next-intl";

import { COMPARE_ITEMS, LANGUAGES } from "@/lib/content";
import { cn } from "@/lib/utils";
import { Icon } from "./icon";

const rowClass = "grid grid-cols-[1fr_1fr_1fr_1.4fr_1.1fr] sm:grid-cols-[minmax(0,2.4fr)_repeat(5,minmax(0,1fr))]";

/**
 * Byg beside other languages. On a phone each feature sits above its answers.
 * The roles keep it a table for screen readers, since grid display drops them.
 */
export function CompareMatrix() {
  const t = useTranslations("compare");
  return (
    <table role="table" className="mt-8 block w-full text-left">
      <thead role="rowgroup" className="block">
        <tr role="row" className={cn(rowClass, "border-b border-border-strong")}>
          <th role="columnheader" scope="col" className="sr-only sm:not-sr-only sm:py-3 sm:font-medium sm:text-muted-foreground">
            {t("feature")}
          </th>
          {LANGUAGES.map((language, index) => (
            <th
              key={language}
              role="columnheader"
              scope="col"
              translate="no"
              className={cn(
                "flex items-center justify-center py-3 text-[11px] font-semibold min-[375px]:text-xs sm:text-sm",
                index === 0 && "rounded-t-xl sm:bg-muted",
              )}
            >
              {language}
            </th>
          ))}
        </tr>
      </thead>
      <tbody role="rowgroup" className="block">
        {COMPARE_ITEMS.map(({ id, answers }) => (
          <tr key={id} role="row" className={cn(rowClass, "border-b")}>
            <th role="rowheader" scope="row" className="col-span-5 pt-4 font-medium text-pretty sm:col-span-1 sm:py-3.5 sm:pr-4">
              {t(`items.${id}`)}
            </th>
            {answers.map((answer, index) => (
              <td
                key={LANGUAGES[index]}
                role="cell"
                className={cn("flex items-center justify-center py-3 sm:py-3.5", index === 0 && "sm:bg-muted")}
              >
                {answer === "yes" ? (
                  <span
                    className={cn(
                      "flex size-6 items-center justify-center rounded-full",
                      index === 0 ? "bg-brand-solid text-white" : "bg-foreground text-background",
                    )}
                  >
                    <Icon icon={faCheck} className="size-3" />
                    <span className="sr-only">{t("answers.yes")}</span>
                  </span>
                ) : answer === "partly" ? (
                  <span className="text-xs font-medium sm:text-sm">{t("answers.partly")}</span>
                ) : (
                  <span className="text-muted-foreground">
                    <Icon icon={faMinus} className="size-3.5" />
                    <span className="sr-only">{t("answers.no")}</span>
                  </span>
                )}
              </td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}
