import { useTranslations } from "next-intl";

import type { Locale } from "@/i18n/config";
import { CONTACT_EMAIL } from "@/lib/site";
import { ResetConsentButton } from "./analytics";
import { PageShell } from "./page-shell";
import { Surface } from "./surface";

export function PrivacyPage({ locale }: { locale: Locale }) {
  const t = useTranslations("privacy");
  return (
    <PageShell locale={locale} path="/privacy">
      <Surface className="sm:py-16">
        <div className="mx-auto max-w-2xl">
          <h1 className="text-4xl font-bold tracking-tight sm:text-5xl">{t("title")}</h1>
          <p className="mt-5 text-lg leading-relaxed text-muted-foreground">{t("intro")}</p>
          {(["analytics", "declined", "hosting", "choice", "contact"] as const).map((key) => (
            <section key={key} className="mt-10">
              <h2 className="text-lg font-semibold">{t(`${key}.title`)}</h2>
              <p className="mt-2 leading-relaxed text-pretty text-muted-foreground">{t(`${key}.body`)}</p>
              {key === "choice" ? (
                <div className="mt-4">
                  <ResetConsentButton label={t("choice.button")} />
                </div>
              ) : null}
              {key === "contact" ? (
                <a
                  href={`mailto:${CONTACT_EMAIL}`}
                  data-press
                  className="mt-3 inline-block cursor-pointer rounded font-medium text-brand-text outline-none transition-transform duration-150 ease-in-out hover:underline focus-visible:ring-[3px] focus-visible:ring-ring active:scale-[0.97]"
                >
                  {CONTACT_EMAIL}
                </a>
              ) : null}
            </section>
          ))}
          <p className="mt-12 text-sm text-muted-foreground">{t("updated")}</p>
        </div>
      </Surface>
    </PageShell>
  );
}
