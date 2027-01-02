import { faCheck } from "@fortawesome/pro-solid-svg-icons";
import { useTranslations } from "next-intl";

import { STAGES, STATUS_ITEMS, type Stage } from "@/lib/content";
import { cn } from "@/lib/utils";
import { Icon } from "./icon";

const marks: Record<Stage, string> = {
  today: "bg-brand-solid text-white",
  early: "border-2 border-brand-text",
  planned: "border-2 border-muted-foreground/60 border-dotted",
};

/** Every feature against how far it has come. Shape tells the stages apart, not only color. */
export function StatusMatrix() {
  const t = useTranslations("status");
  return (
    <table className="mt-8 w-full table-fixed border-collapse text-left text-sm sm:text-base">
      <thead>
        <tr className="border-b border-border-strong">
          <th scope="col" className="w-[40%] py-3 min-[375px]:w-[46%] font-medium text-muted-foreground sm:w-1/2">
            {t("feature")}
          </th>
          {STAGES.map((stage) => (
            <th key={stage} scope="col" className="py-3 text-center text-[11px] font-semibold min-[375px]:text-xs sm:text-sm">
              {t(`stages.${stage}`)}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {STATUS_ITEMS.map((item) => (
          <tr key={item.id} className="border-b transition-colors duration-100 hover:bg-muted/60">
            <th
              scope="row"
              className={cn("py-3.5 pr-3 font-medium text-pretty", item.stage === "planned" && "text-muted-foreground")}
            >
              {t(`items.${item.id}`)}
            </th>
            {STAGES.map((stage) => (
              <td key={stage} className="text-center align-middle">
                {stage === item.stage ? (
                  <span className={cn("inline-flex size-6 items-center justify-center rounded-full align-middle", marks[stage])}>
                    {stage === "today" ? <Icon icon={faCheck} className="size-3" /> : null}
                    <span className="sr-only">{t(`stages.${stage}`)}</span>
                  </span>
                ) : null}
              </td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}
