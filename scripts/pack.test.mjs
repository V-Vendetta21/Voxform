import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const source = join(root, 'releases/src/2026-w52');

/** A releases folder of its own, a copy of a real pack source, and a way to run the script on them. */
function sandbox(t) {
  const dir = mkdtempSync(join(tmpdir(), 'voxform-pack-'));
  t.after(() => rmSync(dir, { recursive: true }));
  writeFileSync(join(dir, 'index.json'), '{"schema":1,"app":{},"packs":[]}');
  const src = join(dir, 'src');
  cpSync(source, src, { recursive: true });
  const run = (...a) => spawnSync(process.execPath, [join(root, 'scripts/pack.mjs'), ...a], { env: { ...process.env, VOXFORM_RELEASES: dir }, encoding: 'utf8' });
  const edit = (file, f) => {
    const p = join(src, file);
    const v = JSON.parse(readFileSync(p, 'utf8'));
    f(v);
    writeFileSync(p, JSON.stringify(v));
  };
  return { dir, src, run, edit };
}

test('listed packs verify, and tampering is noticed', (t) => {
  const { dir, src, run } = sandbox(t);
  assert.equal(run(src).status, 0);
  assert.equal(run('--check').status, 0);
  const f = join(dir, 'packs/2026-w52.json');
  writeFileSync(f, readFileSync(f, 'utf8').replace('Night Bus', 'Night Bug'));
  const r = run('--check');
  assert.equal(r.status, 1);
  assert.match(r.stdout, /checksum differs/);
});

test('content cannot change under the same version', (t) => {
  const { src, run, edit } = sandbox(t);
  run(src);
  edit('01-night-bus.json', (p) => (p.gain_db = 1));
  assert.match(run(src).stderr, /Raise the version/);
  edit('pack.json', (p) => (p.version = '1.0.1'));
  assert.equal(run(src).status, 0);
});

test('bad presets and reserved names are refused', (t) => {
  const { src, run, edit } = sandbox(t);
  edit('01-night-bus.json', (p) => (p.id = 'user.night-bus'));
  edit('02-porcelain.json', (p) => (p.chain[0].params.pitch = 99));
  const r = run(src);
  assert.equal(r.status, 1);
  assert.match(r.stderr, /user namespace/);
  assert.match(r.stderr, /pitch/);
});

test('the packs in this repository match their sources', () => {
  const r = spawnSync(process.execPath, [join(root, 'scripts/pack.mjs'), '--check'], { encoding: 'utf8' });
  assert.equal(r.status, 0, r.stdout);
  const pack = JSON.parse(readFileSync(join(root, 'releases/packs/2026-w52.json'), 'utf8'));
  assert.equal(pack.presets.length, 5);
});
