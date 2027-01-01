// Writes public/og/{en,da,es}.png, the images shown when a page is shared.
// Run with `npm run og` after changing hero text or the logo.
import { mkdir, readFile, writeFile } from "node:fs/promises";

import { ImageResponse } from "next/og.js";
import { createElement as h } from "react";

const LOCALES = ["en", "da", "es"];
const root = new URL("../", import.meta.url);
const read = (path) => readFile(new URL(path, root), "utf8");

// The outlines live in the logo component, so the logo has one source.
const logoSource = await read("src/components/site/logo.tsx");

function outline(name) {
  const match = logoSource.match(new RegExp(`const ${name} =\\s*"([^"]+)"`));
  if (!match) throw new Error(`${name} not found in logo.tsx`);
  return match[1];
}

function svgImage({ viewBox, paths, fill, left, top, scale }) {
  const [, , boxWidth, boxHeight] = viewBox.split(" ").map(Number);
  const width = Math.round(boxWidth * scale);
  const height = Math.round(boxHeight * scale);
  const shapes = paths.map((d) => `<path fill-rule="evenodd" d="${d}"/>`).join("");
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="${viewBox}" fill="${fill}">${shapes}</svg>`;
  return h("img", {
    src: `data:image/svg+xml;base64,${Buffer.from(svg).toString("base64")}`,
    width,
    height,
    style: { position: "absolute", left, top },
  });
}

function text(content, style) {
  return h("div", { style: { position: "absolute", left: 91, display: "flex", ...style } }, content);
}

const fonts = await Promise.all(
  [
    [400, "Inter_400Regular.ttf"],
    [700, "Inter_700Bold.ttf"],
  ].map(async ([weight, file]) => ({
    name: "Inter",
    weight,
    style: "normal",
    data: await readFile(new URL(`scripts/fonts/${file}`, root)),
  })),
);

await mkdir(new URL("public/og/", root), { recursive: true });

for (const locale of LOCALES) {
  const { hero } = JSON.parse(await read(`messages/${locale}.json`));
  const image = h(
    "div",
    {
      style: {
        display: "flex",
        position: "relative",
        width: "100%",
        height: "100%",
        backgroundColor: "#111113",
        fontFamily: "Inter",
      },
    },
    svgImage({
      viewBox: "331 120 1510 580",
      paths: [outline("LOCKUP")],
      fill: "#FFFFFF",
      left: 82,
      top: 62,
      scale: 0.22,
    }),
    svgImage({
      viewBox: "339 125 453 464",
      paths: [outline("MARK_LEFT"), outline("MARK_RIGHT")],
      fill: "#007AFF",
      left: 822,
      top: 233,
      scale: 0.687,
    }),
    text(hero.title, { top: 236, fontSize: 80, fontWeight: 700, letterSpacing: "-0.045em", color: "#FFFFFF" }),
    text(hero.body, { top: 356, width: 640, fontSize: 28, lineHeight: "42px", color: "#C7C7CC", textWrap: "balance" }),
    text("byg.dev", { top: 541, fontSize: 24, fontWeight: 700, color: "#5AA8FF" }),
  );
  const response = new ImageResponse(image, { width: 1200, height: 630, fonts });
  await writeFile(new URL(`public/og/${locale}.png`, root), Buffer.from(await response.arrayBuffer()));
  console.log(`public/og/${locale}.png`);
}
