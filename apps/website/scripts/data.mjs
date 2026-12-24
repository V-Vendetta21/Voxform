/* Asks the WebAssembly engine for its voices, spaces, traces and Timeline curves, so that the page shows
   what the engine really contains. Runs before every build. With `--compare new.wasm` it checks that the
   engine in public/ knows the same things as a freshly built one. */
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';

const at = (p) => new URL(`../${p}`, import.meta.url);
async function read(file) {
  const { instance } = await WebAssembly.instantiate(readFileSync(file));
  const e = instance.exports;
  const demo = e.vf_new(48_000);
  const size = e.vf_library(demo);
  if (!size) throw new Error('The engine returned no library.');
  return JSON.parse(Buffer.from(e.memory.buffer, e.vf_text(demo), size).toString());
}

const library = await read(at('public/engine/voxform.wasm'));
const [, , flag, fresh] = process.argv;
if (flag === '--compare') {
  if (JSON.stringify(await read(fresh)) !== JSON.stringify(library)) {
    console.error('The engine of the website is out of date. Run `npm run wasm -w apps/website` and commit public/engine/voxform.wasm.');
    process.exit(1);
  }
  console.log('The website has the current engine.');
} else {
  mkdirSync(at('src/generated'), { recursive: true });
  writeFileSync(at('src/generated/library.json'), JSON.stringify(library));
  console.log(`${library.presets.length} presets, engine ${library.engine}`);
}
