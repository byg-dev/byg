import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, test } from "node:test";

function flatten(value, prefix = "", out = new Map()) {
  for (const [key, child] of Object.entries(value)) {
    const path = prefix ? `${prefix}.${key}` : key;
    if (typeof child === "object" && child !== null) flatten(child, path, out);
    else out.set(path, child);
  }
  return out;
}

const load = (locale) =>
  flatten(JSON.parse(readFileSync(new URL(`../messages/${locale}.json`, import.meta.url), "utf8")));

// Names, brand lines and words that are the same in that language.
const sameEverywhere = ["hero.title", "hero.github", "agents.terminal", "agents.json", "privacyMeta.imageAlt"];
const sameAsEnglish = {
  da: new Set([...sameEverywhere, "privacy.hosting.title", "markdown.links", "markdown.guide", "nav.menu", "nav.system", "nav.links.guide.title"]),
  es: new Set([...sameEverywhere, "compare.answers.no"]),
};

const placeholders = (message) => [...message.matchAll(/\{\s*([\w-]+)|<\/?([\w-]+)>/g)].map((m) => m[0]).sort();

const english = load("en");

for (const locale of ["da", "es"]) {
  describe(`messages/${locale}.json`, () => {
    const messages = load(locale);

    test("has exactly the English keys", () => {
      assert.deepEqual([...messages.keys()].sort(), [...english.keys()].sort());
    });

    test("has no empty strings", () => {
      const empty = [...messages].filter(([, value]) => typeof value !== "string" || !value.trim());
      assert.deepEqual(empty, []);
    });

    test("is translated", () => {
      const copied = [...messages.keys()].filter(
        (key) => !sameAsEnglish[locale].has(key) && messages.get(key) === english.get(key),
      );
      assert.deepEqual(copied, []);
    });

    test("keeps the placeholders", () => {
      for (const [key, value] of english) {
        assert.deepEqual(placeholders(messages.get(key) ?? ""), placeholders(value), key);
      }
    });
  });
}
