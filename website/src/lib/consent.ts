/** The visitor's analytics choice, kept only in their own browser. */
export type Consent = "granted" | "denied";

const KEY = "byg-analytics";
const CHANGE = "byg-analytics-change";

// Used when storage is blocked, so the choice still holds for this visit.
let fallback: Consent | null = null;

export function readConsent(): Consent | null {
  try {
    const value = localStorage.getItem(KEY);
    return value === "granted" || value === "denied" ? value : fallback;
  } catch {
    return fallback;
  }
}

export function writeConsent(value: Consent | null): void {
  fallback = value;
  try {
    if (value) localStorage.setItem(KEY, value);
    else localStorage.removeItem(KEY);
  } catch {
    // Kept in memory above.
  }
  window.dispatchEvent(new Event(CHANGE));
}

export function subscribeConsent(onChange: () => void): () => void {
  window.addEventListener(CHANGE, onChange);
  window.addEventListener("storage", onChange);
  // The Back button can restore an old page that missed the change.
  window.addEventListener("pageshow", onChange);
  return () => {
    window.removeEventListener(CHANGE, onChange);
    window.removeEventListener("storage", onChange);
    window.removeEventListener("pageshow", onChange);
  };
}

/** Deletes Google Analytics cookies on this host and its parent domain. */
export function clearAnalyticsCookies(): void {
  for (const cookie of document.cookie.split("; ")) {
    const name = cookie.split("=")[0] ?? "";
    if (!name.startsWith("_ga")) continue;
    for (const domain of ["", `; domain=${location.hostname}`, `; domain=.${location.hostname}`]) {
      document.cookie = `${name}=; path=/; max-age=0${domain}`;
    }
  }
}
