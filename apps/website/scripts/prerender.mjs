/* Puts the finished markup into index.html, so that the page can be read before, or without, JavaScript. */
import { readFileSync, rmSync, writeFileSync } from 'node:fs';

const at = (p) => new URL(`../${p}`, import.meta.url);
const { render } = await import(at('.ssr/server.js').href);
const html = readFileSync(at('dist/index.html'), 'utf8');
if (!html.includes('<!--page-->')) throw new Error('The place for the page is missing from index.html.');
const page = render();
writeFileSync(at('dist/index.html'), html.replace('<!--page-->', () => page));
// The licences ask that their texts go along with the code. The list of the desktop app covers the engine,
// React and the fonts. Lenis is only used here.
const licences = [
  readFileSync(at('../../THIRD_PARTY_LICENSES.txt'), 'utf8'),
  `lenis\n\n${readFileSync(at('../../node_modules/lenis/LICENSE'), 'utf8')}`,
];
writeFileSync(at('dist/licenses.txt'), licences.join(`\n${'='.repeat(100)}\n`));
rmSync(at('.ssr'), { recursive: true });
console.log(`prerendered ${(page.length / 1024).toFixed(0)} kB`);
