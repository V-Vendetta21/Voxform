/* Draws public/og.png, the picture for shared links, from the built page. Needs a preview server and Playwright. */
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const { chromium } = createRequire(import.meta.url)('playwright');
const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1200, height: 630 }, reducedMotion: 'reduce', bypassCSP: true });
await page.goto(process.env.SITE_URL ?? 'http://localhost:4173/');
await page.addStyleTag({
  content: `.wrap { width: calc(100% - 128px) !important } .top .wrap { height: 92px } .top nav, .top .btn, .hero-text > div, .hero-foot, section:not(.hero) { display: none !important }
    .top { position: static; border: 0 } .top svg { height: 34px; width: auto }
    .hero { min-height: 538px; height: 538px; padding: 0 0 16px; grid-template-rows: auto 1fr } .hero-text { grid-template-columns: 1fr; padding-bottom: 28px } h1 { font-size: 100px !important }`,
});
await page.waitForTimeout(600);
await page.screenshot({ path: fileURLToPath(new URL('../public/og.png', import.meta.url)) });
await browser.close();
