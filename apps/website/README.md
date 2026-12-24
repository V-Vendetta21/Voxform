# Website

A static page built with Vite and React. The build renders it to HTML, so it can be read before, or without,
JavaScript.

```bash
npm install
npm run dev -w apps/website
```

- **The demo is the real engine.** `public/engine/voxform.wasm` is `engine/wasm` compiled for the browser.
  After a change to the engine or to the presets, run `npm run wasm -w apps/website` and commit the file.
  CI compares it with a fresh build. The list of voices, the waveforms and the Timeline curves on the page
  come out of the same file.
- **The download appears by itself** when a release with an installer is published on GitHub. Before that the
  page says that there is none.
- **Tests** run in a real browser: `npm run build -w apps/website`, then `npm run test:browser -w apps/website`.
  They need Playwright with Chromium (`npm install --global playwright`, with `NODE_PATH` set to
  `npm root --global`). `SITE_URL` points them at another copy of the page.
- **Pictures**: `public/shots` holds screenshots of the application. `scripts/og.mjs` draws the picture for
  shared links from the page.
- **Hosting**: `vercel.json` holds the headers and the build commands. The address of the site is in `.env`.
  Only `main` is deployed, there are no previews.
