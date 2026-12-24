import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { markdown } from '../docs.mjs';
import { spec, validate } from '../index.mjs';

const root = fileURLToPath(new URL('../../../', import.meta.url));
const presets = join(root, 'presets');
const files = readdirSync(presets, { recursive: true }).filter((f) => f.endsWith('.json')).map((f) => join(presets, f));
const engine = ['debug', 'release'].map((d) => join(root, 'target', d, process.platform === 'win32' ? 'voxform.exe' : 'voxform')).find(existsSync);

const base = () => ({ schema: 1, kind: 'voice', id: 'me.test', version: '1.0.0', name: 'Test', description: '', category: 'custom', engine: 1, author: 'Me', license: 'CC0-1.0', chain: [{ stage: 'voice', params: { pitch: 2 } }] });
const timeline = JSON.parse(readFileSync(files.find((f) => f.includes('decades')), 'utf8'));
const GOOD = {
  base: base(),
  empty: { ...base(), chain: [] },
  editor: { $schema: './preset.schema.json', ...base() },
  disabled: { ...base(), chain: [{ stage: 'drive', enabled: false, params: { shape: 'fold' } }] },
};
const BAD = {
  schema: { ...base(), schema: 2 },
  engine: { ...base(), engine: 99 },
  kind: { ...base(), kind: 'melody' },
  id: { ...base(), id: 'NoNamespace' },
  version: { ...base(), version: '1.0' },
  name: { ...base(), name: ' ' },
  long: { ...base(), name: 'x'.repeat(33) },
  author: { ...base(), author: undefined },
  licence: { ...base(), license: '' },
  tags: { ...base(), tags: Array(9).fill('a') },
  gain: { ...base(), gain_db: 40 },
  extra: { ...base(), script: 'alert(1)' },
  stage: { ...base(), chain: [{ stage: 'plugin', params: {} }] },
  param: { ...base(), chain: [{ stage: 'voice', params: { path: 3 } }] },
  range: { ...base(), chain: [{ stage: 'voice', params: { pitch: 900 } }] },
  type: { ...base(), chain: [{ stage: 'voice', params: { pitch: 'high' } }] },
  choice: { ...base(), chain: [{ stage: 'drive', params: { shape: 'square' } }] },
  stageField: { ...base(), chain: [{ stage: 'voice', params: {}, dll: 'x.dll' }] },
  voices: { ...base(), chain: [{ stage: 'voice', params: {} }, { stage: 'voice', params: {} }] },
  reverbs: { ...base(), chain: Array(3).fill({ stage: 'reverb', params: {} }) },
  many: { ...base(), chain: Array(13).fill({ stage: 'eq', params: {} }) },
  anchors: { ...base(), anchors: timeline.anchors },
  order: { ...timeline, anchors: [...timeline.anchors].reverse() },
  noAnchors: { ...timeline, anchors: undefined },
};

test('every bundled preset is valid', () => {
  assert.ok(files.length >= 38);
  for (const f of files) assert.deepEqual(validate(readFileSync(f, 'utf8')), [], f);
});

test('accepts good and explains bad presets', () => {
  for (const [k, p] of Object.entries(GOOD)) assert.deepEqual(validate(JSON.stringify(p)), [], k);
  for (const [k, p] of Object.entries(BAD)) assert.ok(validate(JSON.stringify(p)).length, k);
  for (const text of ['', '[]', 'null', '{"schema":1}', ' '.repeat(70_000)]) assert.ok(validate(text).length);
});

test('agrees with the engine', { skip: !engine && 'build voxform-cli first' }, () => {
  const dir = mkdtempSync(join(tmpdir(), 'voxform-parity-'));
  try {
    for (const [k, p] of Object.entries({ ...GOOD, ...BAD })) {
      const f = join(dir, `${k}.json`);
      writeFileSync(f, JSON.stringify(p));
      assert.equal(spawnSync(engine, ['lint', f]).status === 0, k in GOOD, k);
    }
  } finally {
    rmSync(dir, { recursive: true });
  }
});

test('generated files are current', { skip: !engine && 'build voxform-cli first' }, () => {
  assert.deepEqual(spec, JSON.parse(execFileSync(engine, ['spec'])));
  assert.deepEqual(JSON.parse(readFileSync(new URL('../preset.schema.json', import.meta.url))), JSON.parse(execFileSync(engine, ['spec', '--schema'])));
  assert.equal(readFileSync(join(root, 'docs/stages.md'), 'utf8').replace(/\r/g, ''), markdown(), 'run node packages/preset-schema/docs.mjs');
});
