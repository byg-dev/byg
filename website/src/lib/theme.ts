export const THEMES = ["light", "dark", "system"] as const;
export type Theme = (typeof THEMES)[number];

const KEY = "byg-theme";
const CHANGE = "byg-theme-change";

/** Runs before first paint, so the page never flashes the wrong theme. */
export const THEME_SCRIPT = `(function(){function s(){try{return localStorage.getItem("${KEY}")}catch(e){return null}}function a(d){document.documentElement.classList.toggle("dark",d)}var m=matchMedia("(prefers-color-scheme: dark)"),t=s();a(t?t==="dark":m.matches);m.addEventListener("change",function(e){if(!s())a(e.matches)})})()`;

export function readTheme(): Theme {
  try {
    const value = localStorage.getItem(KEY);
    return value === "light" || value === "dark" ? value : "system";
  } catch {
    return "system";
  }
}

export function writeTheme(theme: Theme): void {
  const dark = theme === "system" ? matchMedia("(prefers-color-scheme: dark)").matches : theme === "dark";
  document.documentElement.classList.toggle("dark", dark);
  try {
    if (theme === "system") localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, theme);
  } catch {
    // Storage can be blocked. The choice then lasts for this page.
  }
  window.dispatchEvent(new Event(CHANGE));
}

export function subscribeTheme(onChange: () => void): () => void {
  window.addEventListener(CHANGE, onChange);
  window.addEventListener("storage", onChange);
  return () => {
    window.removeEventListener(CHANGE, onChange);
    window.removeEventListener("storage", onChange);
  };
}
