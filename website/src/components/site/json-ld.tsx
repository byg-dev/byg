import { useTranslations } from "next-intl";

import { locales, type Locale } from "@/i18n/config";
import { FAQ_ITEMS } from "@/lib/content";
import { absoluteUrl, GITHUB_URL, SITE_URL } from "@/lib/site";

/** Structured data built from the same text the page shows. */
export function JsonLd({ locale }: { locale: Locale }) {
  const meta = useTranslations("meta");
  const faq = useTranslations("faq");
  const url = absoluteUrl(locale, "/");
  const graph = [
    {
      "@type": "Organization",
      "@id": `${SITE_URL}/#organization`,
      name: "Byg",
      url: SITE_URL,
      logo: `${SITE_URL}/brand/favicon-512.png`,
      sameAs: ["https://github.com/byg-dev"],
    },
    {
      "@type": "WebSite",
      "@id": `${SITE_URL}/#website`,
      name: "Byg",
      url: SITE_URL,
      inLanguage: locales,
      publisher: { "@id": `${SITE_URL}/#organization` },
    },
    {
      "@type": "WebPage",
      "@id": `${url}#webpage`,
      url,
      name: meta("title"),
      description: meta("description"),
      inLanguage: locale,
      isPartOf: { "@id": `${SITE_URL}/#website` },
      about: { "@id": `${SITE_URL}/#language` },
      primaryImageOfPage: `${SITE_URL}/og/${locale}.png`,
    },
    {
      "@type": "ComputerLanguage",
      "@id": `${SITE_URL}/#language`,
      name: "Byg",
      url: SITE_URL,
      description: meta("description"),
      sameAs: [GITHUB_URL],
    },
    {
      "@type": "SoftwareSourceCode",
      "@id": `${SITE_URL}/#source`,
      name: "Byg",
      codeRepository: GITHUB_URL,
      license: "https://www.apache.org/licenses/LICENSE-2.0",
      about: { "@id": `${SITE_URL}/#language` },
    },
    {
      "@type": "FAQPage",
      "@id": `${url}#faq`,
      inLanguage: locale,
      mainEntity: FAQ_ITEMS.map((item) => ({
        "@type": "Question",
        name: faq(`items.${item}.q`),
        acceptedAnswer: { "@type": "Answer", text: faq(`items.${item}.a`) },
      })),
    },
  ];
  const json = JSON.stringify({ "@context": "https://schema.org", "@graph": graph }).replace(/</g, "\\u003c");
  return <script type="application/ld+json" dangerouslySetInnerHTML={{ __html: json }} />;
}
