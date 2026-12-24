/* The same rules as `Preset::validate` in engine/dsp/src/preset.rs. test/parity.test.mjs keeps the
   two in step by running both over the same files. */

import { readFileSync } from 'node:fs';

export const spec = JSON.parse(readFileSync(new URL('./stages.json', import.meta.url), 'utf8'));
export const MAX_BYTES = 64 * 1024;

const FIELDS = ['schema', 'kind', 'id', 'version', 'name', 'description', 'category', 'tags', 'engine', 'author', 'license', 'attribution', 'experimental', 'gain_db', 'chain', 'anchors', '$schema'];
const REQUIRED = { schema: 'number', kind: 'string', id: 'string', version: 'string', name: 'string', description: 'string', category: 'string', engine: 'number', author: 'string', license: 'string' };
const chars = (s) => [...s].length;
const isObject = (v) => v !== null && typeof v === 'object' && !Array.isArray(v);
const within = (v, lo, hi) => typeof v === 'number' && Number.isFinite(v) && v >= lo && v <= hi;

/**
 * Checks one preset. Returns a list of `{ at, message }`, empty if the preset is valid.
 * @param {string | object} input JSON text or an already parsed preset
 */
export function validate(input) {
  const out = [];
  const bad = (at, message) => out.push({ at, message });
  let p = input;
  if (typeof input === 'string') {
    if (Buffer.byteLength(input) > MAX_BYTES) return [{ at: '/', message: `larger than ${MAX_BYTES / 1024} KiB` }];
    try {
      p = JSON.parse(input);
    } catch (e) {
      return [{ at: '/', message: `not valid JSON: ${e.message}` }];
    }
  }
  if (!isObject(p)) return [{ at: '/', message: 'must be an object' }];

  for (const k of Object.keys(p)) if (!FIELDS.includes(k)) bad(`/${k}`, 'unknown field');
  for (const [k, type] of Object.entries(REQUIRED)) if (typeof p[k] !== type) bad(`/${k}`, `is required and must be a ${type}`);
  if (!Array.isArray(p.chain)) bad('/chain', 'is required and must be a list');
  if (p.tags !== undefined && !(Array.isArray(p.tags) && p.tags.every((t) => typeof t === 'string'))) bad('/tags', 'must be a list of words');
  if (p.anchors !== undefined && !Array.isArray(p.anchors)) bad('/anchors', 'must be a list');
  if (p.attribution != null && typeof p.attribution !== 'string') bad('/attribution', 'must be text');
  if (p.experimental !== undefined && typeof p.experimental !== 'boolean') bad('/experimental', 'must be true or false');
  if (out.length) return out;

  if (p.schema !== spec.schema) bad('/schema', `unsupported schema ${p.schema}, this version understands ${spec.schema}`);
  if (!Number.isInteger(p.engine) || p.engine < 1 || p.engine > spec.engine) bad('/engine', `needs engine level ${p.engine}, the current one is ${spec.engine}`);
  if (!['voice', 'soundspace', 'timeline'].includes(p.kind)) bad('/kind', 'must be voice, soundspace or timeline');
  if (p.id.length > 80 || !/^[a-z0-9-]+(\.[a-z0-9-]+)+$/.test(p.id)) bad('/id', 'use lowercase letters, digits and hyphens with a namespace, e.g. my-name.night-train');
  if (!/^\d{1,5}\.\d{1,5}\.\d{1,5}$/.test(p.version)) bad('/version', 'use MAJOR.MINOR.PATCH');
  if (!p.name.trim() || chars(p.name) > 32) bad('/name', '1 to 32 characters');
  if (chars(p.description) > 200) bad('/description', 'at most 200 characters');
  if (!p.author.trim() || chars(p.author) > 80) bad('/author', '1 to 80 characters');
  if (!p.license.trim() || chars(p.license) > 40) bad('/license', 'an SPDX identifier such as CC0-1.0');
  if ((p.tags ?? []).length > 8 || (p.tags ?? []).some((t) => !t || chars(t) > 24)) bad('/tags', 'at most 8 tags of 1 to 24 characters');
  if (!within(p.gain_db ?? 0, -24, 12)) bad('/gain_db', 'must be between -24 and 12');
  if (p.chain.length > spec.max_stages) bad('/chain', `at most ${spec.max_stages} stages`);

  p.chain.forEach((s, i) => {
    const at = `/chain/${i}`;
    if (!isObject(s)) return bad(at, 'must be an object');
    for (const k of Object.keys(s)) if (!['stage', 'enabled', 'params'].includes(k)) bad(`${at}/${k}`, 'unknown field');
    if (s.enabled !== undefined && typeof s.enabled !== 'boolean') bad(`${at}/enabled`, 'must be true or false');
    const def = spec.stages.find((x) => x.id === s.stage);
    if (!def) return bad(`${at}/stage`, `unknown stage "${s.stage}"`);
    if (s.params !== undefined && !isObject(s.params)) return bad(`${at}/params`, 'must be an object');
    for (const [k, v] of Object.entries(s.params ?? {})) {
      const param = def.params.find((x) => x.id === k);
      if (!param) bad(`${at}/params/${k}`, `stage "${s.stage}" has no parameter "${k}"`);
      else if (param.curve.type === 'choice') param.curve.options.includes(v) || bad(`${at}/params/${k}`, `must be one of ${param.curve.options.join(', ')}`);
      else if (typeof v !== 'number') bad(`${at}/params/${k}`, 'must be a number');
      else if (!within(v, param.min, param.max)) bad(`${at}/params/${k}`, `${v} is outside ${param.min} to ${param.max} ${param.unit}`.trimEnd());
    }
  });
  const count = (id) => p.chain.filter((s) => s?.stage === id).length;
  if (count('voice') > 1) bad('/chain', 'only one voice stage is allowed; use its layers instead');
  if (count('reverb') > 2) bad('/chain', 'at most two reverb stages');

  const anchors = p.anchors ?? [];
  if (p.kind !== 'timeline') {
    if (anchors.length) bad('/anchors', 'only timeline presets have anchors');
    return out;
  }
  if (anchors.length < 2 || anchors.length > 24) bad('/anchors', '2 to 24 anchors');
  anchors.forEach((a, i) => {
    const at = `/anchors/${i}`;
    if (!isObject(a) || typeof a.label !== 'string' || !isObject(a.params)) return bad(at, 'needs age, label and params');
    if (!within(a.age, 5, 120)) bad(`${at}/age`, 'must be between 5 and 120');
    if (i && a.age <= anchors[i - 1]?.age) bad('/anchors', 'ages must increase');
    for (const [k, v] of Object.entries(a.params)) {
      const [stage, id] = k.split('.');
      const param = p.chain.some((s) => s?.stage === stage) && spec.stages.find((x) => x.id === stage)?.params.find((x) => x.id === id);
      if (!param) bad(`${at}/params/${k}`, 'must name a stage.param that is present in the chain');
      else if (param.curve.type === 'choice') bad(`${at}/params/${k}`, 'choices cannot be interpolated');
      else if (!within(v, param.min, param.max)) bad(`${at}/params/${k}`, `${v} is outside ${param.min} to ${param.max}`);
    }
  });
  return out;
}
