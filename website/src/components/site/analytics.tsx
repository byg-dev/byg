"use client";

import { useEffect, useSyncExternalStore } from "react";

import { Button } from "@/components/ui/button";
import { clearAnalyticsCookies, readConsent, subscribeConsent, writeConsent } from "@/lib/consent";

declare global {
  interface Window {
    dataLayer?: unknown[];
    gtag?: (...args: unknown[]) => void;
  }
}

function loadAnalytics(measurementId: string) {
  if (window.gtag) return;
  window.dataLayer = [];
  window.gtag = function gtag() {
    // Google's tag reads the arguments object itself, not an array.
    // eslint-disable-next-line prefer-rest-params
    window.dataLayer?.push(arguments);
  };
  window.gtag("js", new Date());
  window.gtag("config", measurementId, {
    allow_google_signals: false,
    allow_ad_personalization_signals: false,
  });
  const script = document.createElement("script");
  script.async = true;
  script.src = `https://www.googletagmanager.com/gtag/js?id=${measurementId}`;
  document.head.append(script);
}

/** Asks once, and loads Google Analytics only after a yes. */
export function Analytics({
  measurementId,
  privacyHref,
  labels,
}: {
  measurementId: string;
  privacyHref: string;
  labels: { label: string; body: string; accept: string; decline: string; more: string };
}) {
  // "pending" on the server, so the bar is never in the prerendered page.
  const consent = useSyncExternalStore(
    subscribeConsent,
    () => readConsent() ?? "unset",
    () => "pending" as const,
  );

  useEffect(() => {
    if (consent === "pending") return;
    if (consent !== "granted") {
      // Stop the tag first, or it can write its cookies again on the way out.
      Object.assign(window, { [`ga-disable-${measurementId}`]: true });
      clearAnalyticsCookies();
      // A loaded tag can't be removed, so start again without it.
      if (window.gtag) location.reload();
      return;
    }
    Object.assign(window, { [`ga-disable-${measurementId}`]: false });
    loadAnalytics(measurementId);
    function onClick(event: MouseEvent) {
      const target = event.target instanceof Element ? event.target.closest("[data-event]") : null;
      const name = target?.getAttribute("data-event");
      if (name) window.gtag?.("event", name);
    }
    document.addEventListener("click", onClick);
    return () => document.removeEventListener("click", onClick);
  }, [consent, measurementId]);

  if (consent !== "unset") return null;

  return (
    <section
      aria-label={labels.label}
      className="fixed inset-x-4 bottom-[calc(5.75rem+env(safe-area-inset-bottom))] z-40 mx-auto flex max-w-2xl flex-col gap-4 rounded-2xl border border-border-strong bg-card p-4 sm:flex-row sm:items-center sm:justify-between sm:pl-6 md:bottom-4"
    >
      <p className="text-sm leading-relaxed">
        {labels.body}{" "}
        <a href={privacyHref} data-press className="inline-block cursor-pointer rounded text-brand-text underline underline-offset-4 outline-none transition-transform duration-150 ease-in-out focus-visible:ring-[3px] focus-visible:ring-ring active:scale-[0.97]">
          {labels.more}
        </a>
      </p>
      <div className="grid shrink-0 grid-cols-2 gap-2">
        <Button variant="outline" size="lg" onClick={() => writeConsent("denied")}>
          {labels.decline}
        </Button>
        <Button variant="outline" size="lg" onClick={() => writeConsent("granted")}>
          {labels.accept}
        </Button>
      </div>
    </section>
  );
}

export function ResetConsentButton({ label }: { label: string }) {
  return (
    <Button
      variant="outline"
      size="lg"
      onClick={() => writeConsent(null)}
    >
      {label}
    </Button>
  );
}
