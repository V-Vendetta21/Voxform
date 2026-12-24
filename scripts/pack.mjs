#!/usr/bin/env node
/* Builds a voice pack from a folder and lists it in releases/index.json.

     node scripts/pack.mjs releases/src/2026-w52
     node scripts/pack.mjs --check                 verifies everything that is listed

   The folder holds pack.json ({ id, version, title, published, notes }) and one file per preset. */

import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { validate } from '../packages/preset-schema/index.mjs';

const MAX_PACK = 2 * 1024 * 1024;
const MAX_PRESETS = 64;
const root = process.env.VOXFORM_RELEASES ?? fileURLToPath(new URL('../releases/', import.meta.url));
const indexFile = join(root, 'index.json');
const index = JSON.parse(readFileSync(indexFile, 'utf8'));
const sha = (b) => createHash('sha256').update(b).digest('hex');
const plain = (s) => typeof s === 'string' && /^[a-z0-9-]{1,60}$/.test(s);
const fail = (m) => {
  console.error(m);
  process.exit(1);
};

/** Problems of a finished pack, including clashes with other packs and bundled voices. */
function check(pack) {
  const out = [];
  if (pack.schema !== 1) out.push('schema must be 1');
  if (!plain(pack.id)) out.push('id: lowercase letters, digits and hyphens');
  if (!/^\d+\.\d+\.\d+$/.test(pack.version ?? '')) out.push('version: MAJOR.MINOR.PATCH');
  if (!pack.title?.trim()) out.push('title is missing');
  if (!pack.presets?.length || pack.presets.length > MAX_PRESETS) out.push(`needs 1 to ${MAX_PRESETS} presets`);
  const seen = new Set();
  for (const p of pack.presets ?? []) {
    validate(p).forEach((i) => out.push(`${p.id ?? '?'} ${i.at}: ${i.message}`));
    if (seen.has(p.id)) out.push(`${p.id} appears twice`);
    if (p.id?.startsWith('user.')) out.push(`${p.id}: the user namespace belongs to people's own presets`);
    seen.add(p.id);
  }
  return out;
}

if (process.argv[2] === '--check') {
  let bad = 0;
  for (const l of index.packs) {
    const file = join(root, l.file);
    const bytes = existsSync(file) ? readFileSync(file) : null;
    const errors = !bytes ? ['file is missing'] : [...(sha(bytes) !== l.sha256 ? ['checksum differs'] : []), ...(bytes.length !== l.bytes ? ['size differs'] : []), ...check(JSON.parse(bytes))];
    if (errors.length) bad++;
    console.log(`${errors.length ? 'FAIL' : 'ok  '} ${l.id} ${l.version}`);
    errors.forEach((e) => console.log(`     ${e}`));
  }
  console.log(`${index.packs.length - bad} of ${index.packs.length} listed packs verified`);
  process.exit(bad ? 1 : 0);
}

const dir = process.argv[2] ?? fail('usage: pack.mjs FOLDER | --check');
const meta = JSON.parse(readFileSync(join(dir, 'pack.json'), 'utf8'));
const presets = readdirSync(dir)
  .filter((f) => f.endsWith('.json') && f !== 'pack.json')
  .sort()
  .map((f) => {
    const { $schema, ...p } = JSON.parse(readFileSync(join(dir, f), 'utf8'));
    return p;
  });
const pack = { schema: 1, id: meta.id, version: meta.version, title: meta.title, presets };
const errors = check(pack);
if (!/^\d{4}-\d{2}-\d{2}$/.test(meta.published ?? '')) errors.push('published: YYYY-MM-DD');
if (errors.length) fail(errors.join('\n'));
const bytes = Buffer.from(JSON.stringify(pack, null, 1) + '\n');
if (bytes.length > MAX_PACK) fail('the pack is larger than 2 MB');
const old = index.packs.find((p) => p.id === pack.id);
if (old && old.version === pack.version && old.sha256 !== sha(bytes)) fail(`${pack.id} ${pack.version} is already listed with other content. Raise the version.`);

mkdirSync(join(root, 'packs'), { recursive: true });
const file = `packs/${pack.id}.json`;
writeFileSync(join(root, file), bytes);
const listing = {
  id: pack.id,
  version: pack.version,
  title: pack.title,
  published: meta.published,
  notes: meta.notes ?? '',
  engine: Math.max(...presets.map((p) => p.engine)),
  file,
  sha256: sha(bytes),
  bytes: bytes.length,
  presets: presets.map(({ id, kind, name, description }) => ({ id, kind, name, description })),
};
index.packs = [listing, ...index.packs.filter((p) => p.id !== pack.id)].sort((a, b) => b.published.localeCompare(a.published));
writeFileSync(indexFile, JSON.stringify(index, null, 2) + '\n');
console.log(`${file}: ${presets.length} presets, ${bytes.length} bytes, sha256 ${listing.sha256}`);
