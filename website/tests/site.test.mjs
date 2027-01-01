// Checks a running site: BASE_URL=http://localhost:3000 node --test tests/site.test.mjs
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, test } from "node:test";

const BASE_URL = process.env.BASE_URL;
const SITE_URL = "https://byg.dev";
const LOCALES = ["en", "da", "es"];
const PATHS = [
  ...readFileSync(new URL("../src/lib/site.ts", import.meta.url), "utf8").matchAll(/\{\s*path:\s*"([^"]+)"/g),
].map((match) => match[1]);

const pagePath = (locale, path) => (locale === "en" ? path : `/${locale}${path === "/" ? "" : path}`);
/** Next drops the slash after the host, so compare URLs in parsed form. */
const normal = (url) => new URL(url).href;
const publicUrl = (locale, path) => normal(`${SITE_URL}${pagePath(locale, path)}`);

const local = (url) => {
  const { pathname, search } = new URL(url, SITE_URL);
  return new URL(pathname + search, BASE_URL);
};
const get = (url) => fetch(local(url), { redirect: "manual" });

function tags(html, name) {
  const markup = html.replace(/(<script\b[^>]*>)[\s\S]*?<\/script>/g, "$1</script>");
  return [...markup.matchAll(new RegExp(`<${name}\\b[^>]*>`, "gi"))].map(([tag]) =>
    Object.fromEntries([...tag.matchAll(/([\w:-]+)="([^"]*)"/g)].map((m) => [m[1].toLowerCase(), m[2]])),
  );
}

const skip = !BASE_URL && "set BASE_URL to a running site to run the site tests";

describe("running site", { skip }, () => {
  test("site.ts lists pages", () => {
    assert.ok(PATHS.includes("/"));
  });

  for (const path of PATHS) {
    for (const locale of LOCALES) {
      test(`page ${pagePath(locale, path)}`, async () => {
        const response = await get(pagePath(locale, path));
        assert.equal(response.status, 200);
        const html = await response.text();

        assert.equal(tags(html, "html")[0]?.lang, locale);
        assert.equal(tags(html, "h1").length, 1, "exactly one h1");

        const links = tags(html, "link");
        const canonical = links.filter((link) => link.rel === "canonical");
        assert.equal(canonical.length, 1);
        assert.equal(normal(canonical[0].href), publicUrl(locale, path));

        const alternates = Object.fromEntries(
          links.filter((link) => link.hreflang).map((link) => [link.hreflang, normal(link.href)]),
        );
        assert.deepEqual(alternates, {
          ...Object.fromEntries(LOCALES.map((l) => [l, publicUrl(l, path)])),
          "x-default": publicUrl("en", path),
        });

        const meta = tags(html, "meta");
        const robots = meta.filter((m) => m.name === "robots" || m.name === "googlebot");
        assert.ok(!robots.some((m) => m.content.includes("noindex")), "no noindex meta");
        assert.ok(!response.headers.get("x-robots-tag")?.includes("noindex"), "no noindex header");

        const jsonLd = [...html.matchAll(/<script type="application\/ld\+json"[^>]*>([\s\S]*?)<\/script>/g)];
        if (path === "/") assert.ok(jsonLd.length > 0, "has JSON-LD");
        for (const [, json] of jsonLd) assert.doesNotThrow(() => JSON.parse(json));

        const image = meta.find((m) => m.property === "og:image")?.content;
        assert.ok(image, "has og:image");
        const imageResponse = await get(image);
        assert.equal(imageResponse.status, 200);
        assert.equal(imageResponse.headers.get("content-type"), "image/png");
      });
    }
  }

  test("sitemap.xml lists exactly the pages", async () => {
    const response = await get("/sitemap.xml");
    assert.equal(response.status, 200);
    const listed = [...(await response.text()).matchAll(/<loc>([^<]+)<\/loc>/g)].map((m) => m[1]);
    const expected = PATHS.flatMap((path) => LOCALES.map((locale) => publicUrl(locale, path)));
    assert.deepEqual(listed.map(normal).sort(), expected.sort());
    for (const url of listed) assert.equal((await get(url)).status, 200, url);
  });

  test("robots.txt points to the sitemap", async () => {
    const response = await get("/robots.txt");
    assert.equal(response.status, 200);
    assert.match(await response.text(), new RegExp(`^Sitemap: ${SITE_URL}/sitemap\\.xml$`, "m"));
  });

  for (const [path, type] of [
    ["/llms.txt", "text/plain"],
    ["/index.md", "text/markdown"],
    ["/da/index.md", "text/markdown"],
    ["/es/index.md", "text/markdown"],
  ]) {
    test(`${path} is ${type}`, async () => {
      const response = await get(path);
      assert.equal(response.status, 200);
      assert.equal(response.headers.get("content-type")?.toLowerCase(), `${type}; charset=utf-8`);
      assert.match(await response.text(), /^# /);
    });
  }

  test("an unknown page is 404", async () => {
    assert.equal((await get("/nope")).status, 404);
  });

  test("/en redirects to /", async () => {
    const response = await get("/en");
    assert.ok([301, 308].includes(response.status), `status ${response.status}`);
    assert.equal(new URL(response.headers.get("location"), BASE_URL).pathname, "/");
  });
});
