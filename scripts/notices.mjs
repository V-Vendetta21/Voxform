#!/usr/bin/env node
/* Writes THIRD_PARTY_LICENSES.txt: every Rust crate and npm package that ends up in the desktop
   application, with the licence texts their authors ask to be passed on.

     node scripts/notices.mjs            writes the file
     node scripts/notices.mjs --check    fails if a dependency is missing from it, or needs a decision */

import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const out = join(root, 'THIRD_PARTY_LICENSES.txt');
const TARGETS = ['x86_64-pc-windows-msvc', 'x86_64-unknown-linux-gnu'];
/** Licences that allow Voxform to be passed on as it is. Anything else needs a person to look at it. */
const FINE = ['MIT', 'MIT-0', 'Apache-2.0', 'Apache-2.0 WITH LLVM-exception', 'BSD-2-Clause', 'BSD-3-Clause', 'ISC', 'Zlib', '0BSD', 'CC0-1.0', 'Unlicense', 'BSL-1.0', 'BlueOak-1.0.0', 'Unicode-3.0', 'OFL-1.1', 'CDLA-Permissive-2.0', 'MPL-2.0'];

/** Is the SPDX expression satisfied by licences in FINE? */
function fine(expr) {
  const or = split(expr.trim(), / OR |\//);
  if (or.length > 1) return or.some(fine);
  const and = split(expr.trim(), / AND /);
  if (and.length > 1) return and.every(fine);
  const e = expr.trim();
  return e.startsWith('(') && e.endsWith(')') ? fine(e.slice(1, -1)) : FINE.includes(e);
}
/** Splits outside parentheses. */
function split(e, sep) {
  const parts = [''];
  let depth = 0;
  for (const t of e.split(new RegExp(`(${sep.source}|[()])`))) {
    if (t === '(') depth++;
    if (t === ')') depth--;
    if (!depth && sep.test(t) && t !== ')') parts.push('');
    else parts[parts.length - 1] += t;
  }
  return parts;
}

const packages = new Map();
for (const target of TARGETS) {
  const meta = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--locked', '--filter-platform', target], { cwd: root, maxBuffer: 1 << 28 }));
  const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
  const byId = new Map(meta.packages.map((p) => [p.id, p]));
  // Only what is linked in: normal dependencies, starting at the application.
  const todo = [meta.packages.find((p) => p.name === 'voxform-desktop').id];
  const seen = new Set(todo);
  while (todo.length)
    for (const d of nodes.get(todo.pop()).deps)
      if (!seen.has(d.pkg) && d.dep_kinds.some((k) => k.kind === null)) {
        seen.add(d.pkg);
        todo.push(d.pkg);
      }
  for (const id of seen) {
    const p = byId.get(id);
    if (p.source) packages.set(`${p.name} ${p.version}`, { licence: p.license ?? 'see text', url: p.repository ?? p.homepage ?? '', dir: dirname(p.manifest_path) });
  }
}
const lock = JSON.parse(readFileSync(join(root, 'package-lock.json'), 'utf8')).packages;
const npm = new Set();
const add = (name) => {
  const at = `node_modules/${name}`;
  if (npm.has(name) || !lock[at]) return;
  npm.add(name);
  if (!lock[at].link) packages.set(`${name} ${lock[at].version}`, { licence: lock[at].license, url: `https://www.npmjs.com/package/${name}`, dir: join(root, at) });
  Object.keys((lock[at].link ? lock[lock[at].resolved] : lock[at]).dependencies ?? {}).forEach(add);
};
Object.keys(lock['apps/desktop'].dependencies).forEach(add);

const names = [...packages.keys()].sort((a, b) => a.localeCompare(b, 'en'));
const odd = names.filter((n) => !fine(packages.get(n).licence));
if (odd.length) {
  console.error('These licences need a decision:\n' + odd.map((n) => `  ${n}: ${packages.get(n).licence}`).join('\n'));
  process.exit(1);
}
if (process.argv[2] === '--check') {
  const text = existsSync(out) ? readFileSync(out, 'utf8') : '';
  const missing = names.filter((n) => !text.includes(`\n${n} | `));
  if (missing.length) {
    console.error(`Run node scripts/notices.mjs. Not listed: ${missing.join(', ')}`);
    process.exit(1);
  }
  console.log(`${names.length} dependencies listed, all licences known`);
  process.exit(0);
}

const texts = new Map();
const without = [];
for (const n of names) {
  const { dir, licence } = packages.get(n);
  let files = existsSync(dir) ? readdirSync(dir).filter((f) => /^(licen[cs]e|copying|notice|unlicense|copyright)/i.test(f) && !/\.(rs|spdx|json)$/i.test(f)) : [];
  // Where MIT can be chosen, its text alone is enough.
  const mit = files.filter((f) => /mit/i.test(f));
  if (mit.length && split(licence, / OR |\//).some((l) => l.trim() === 'MIT')) files = [...mit, ...files.filter((f) => /^(notice|copyright)/i.test(f))];
  let got = false;
  for (const f of files) {
    let text;
    try {
      text = readFileSync(join(dir, f), 'utf8').replace(/\r/g, '').replace(/[ \t]+$/gm, '').trim();
    } catch {
      continue;
    }
    const key = text.replace(/\s+/g, ' ');
    if (!texts.has(key)) texts.set(key, { text, used: [] });
    texts.get(key).used.push(n);
    got = true;
  }
  if (!got) without.push(n);
}
const line = '='.repeat(80);
writeFileSync(
  out,
  [
    'Software used by the Voxform desktop application',
    'Generated by scripts/notices.mjs. THIRD_PARTY_NOTICES.md describes everything else.',
    '',
    ...names.map((n) => `${n} | ${packages.get(n).licence} | ${packages.get(n).url}`),
    '',
    `No licence file is shipped with: ${without.join(', ')}. Their licence is the one named above.`,
    '',
    ...[...texts.values()].flatMap(({ text, used }) => [line, used.join(', '), line, '', text, '']),
  ].join('\n'),
);
console.log(`${names.length} dependencies, ${texts.size} licence texts`);
