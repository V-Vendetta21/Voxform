#!/usr/bin/env node
/* Checks preset files:  node packages/preset-schema/lint.mjs my-voice.json [folder ...] */

import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { validate } from './index.mjs';

const files = [];
const walk = (p) => (statSync(p).isDirectory() ? readdirSync(p).forEach((f) => walk(join(p, f))) : p.endsWith('.json') && !/(^|[\\/])pack\.json$/.test(p) && files.push(p));
process.argv.slice(2).forEach(walk);
if (!files.length) {
  console.error('usage: lint.mjs FILE.json|FOLDER [...]');
  process.exit(2);
}
const ids = new Map();
let failed = 0;
for (const f of files) {
  const text = readFileSync(f, 'utf8');
  const issues = validate(text);
  if (!issues.length) {
    const { id } = JSON.parse(text);
    if (ids.has(id)) issues.push({ at: '/id', message: `is also used by ${ids.get(id)}` });
    ids.set(id, f);
  }
  if (issues.length) failed++;
  console.log(`${issues.length ? 'FAIL' : 'ok  '} ${f}`);
  for (const i of issues) console.log(`     ${i.at}: ${i.message}`);
}
console.log(`${files.length - failed} of ${files.length} valid`);
process.exit(failed ? 1 : 0);
