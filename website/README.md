# byg.dev

The landing page for Byg, in English (`/`), Danish (`/da`) and Spanish (`/es`). Next.js, prerendered, on Cloudflare Workers.

Icons come from Font Awesome Pro, so installing needs a license token in `FONTAWESOME_NPM_AUTH_TOKEN`. The rest of the repository doesn't depend on this folder.

```sh
npm ci
npm run dev
```

| Command | What it does |
| --- | --- |
| `npm run lint && npm run typecheck && npm test` | Static checks and translation parity |
| `BASE_URL=http://localhost:3000 npm test` | Also checks a running site: language links, sitemap, robots, structured data |
| `npm run samples` | Runs the page's examples through `byg` and fails if the output changed. Add `-- --write` to record it |
| `npm run og` | Redraws the sharing images after a text change |
| `npm run deploy` | Builds and deploys to byg.dev |

- Text is in `messages/`. Change all three languages together, and update `lastModified` in `src/lib/site.ts`.
- Colors are tokens in `src/app/globals.css`: a zinc canvas, white cards, thin borders and one blue accent. No shadows or gradients.
- Google Analytics loads only after the visitor accepts.
- The logo outlines in `src/components/site/logo.tsx` come from the official brand kit.
