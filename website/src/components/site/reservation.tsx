import { faCircleCheck, faCircleXmark } from "@fortawesome/pro-solid-svg-icons";
import { useTranslations } from "next-intl";

import { RESERVATION } from "@/lib/content";
import { cn } from "@/lib/utils";
import { Icon } from "./icon";

const delay = (step: number) => ({ animationDelay: `${300 + step * 140}ms` });

/** The proposed reservation syntax beside what each buyer gets. It animates once. */
export function Reservation() {
  const t = useTranslations("reads");
  return (
    <section
      aria-labelledby="reads"
      className="grid min-w-0 gap-8 rounded-2xl bg-brand-solid p-4 text-white sm:p-10 lg:grid-cols-2 lg:items-center lg:gap-12"
    >
      <figure className="min-w-0 rounded-2xl bg-card text-card-foreground lg:order-last">
        <pre
          aria-label={t("label")}
          className="px-5 py-5 font-mono text-[13px] leading-8 min-[375px]:text-[15px] min-[375px]:leading-9 whitespace-pre-wrap sm:px-8 sm:py-8 sm:text-xl sm:leading-11"
        >
          <code translate="no">
            {RESERVATION.map(({ keyword, rest }, index) => (
              <span key={keyword} style={delay(index)} className={cn("block animate-rule", index > 0 && "pl-[2ch] sm:pl-[4ch]")}>
                <span className="font-semibold text-brand-text">{keyword}</span>
                {rest ? ` ${rest}` : null}
              </span>
            ))}
          </code>
        </pre>
        <figcaption className="border-t px-5 py-3 text-sm text-muted-foreground sm:px-8">{t("proposed")}</figcaption>
      </figure>
      <div className="px-2 pb-4 sm:px-0 sm:pb-0">
        <h2 id="reads" className="text-3xl font-semibold tracking-tight text-balance sm:text-4xl">
          {t("title")}
        </h2>
        <p className="mt-4 max-w-md text-lg leading-relaxed text-pretty">{t("body")}</p>
        <ul className="mt-8 divide-y divide-white/25 border-t border-white/25">
          <li style={delay(6)} className="flex animate-rule items-center gap-4 py-4">
            <Icon icon={faCircleCheck} className="size-6 shrink-0" />
            <span>
              <span className="block font-semibold">{t("first")}</span>
              {t("held")}
            </span>
          </li>
          <li style={delay(9)} className="flex animate-rule items-center gap-4 pt-4">
            <Icon icon={faCircleXmark} className="size-6 shrink-0" />
            <span>
              <span className="block font-semibold">{t("second")}</span>
              <code translate="no" className="font-mono text-[15px]">
                NotAvailable
              </code>
            </span>
          </li>
        </ul>
      </div>
    </section>
  );
}
