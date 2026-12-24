#!/usr/bin/env node
/* Writes docs/stages.md from the stage tables of the engine:  node packages/preset-schema/docs.mjs */

import { writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { spec } from './index.mjs';

export function markdown() {
  const out = ['# Stages', '', 'Generated from the engine by `packages/preset-schema/docs.mjs`. Every value that is left out of a preset has the default shown here.', ''];
  for (const s of spec.stages) {
    out.push(`## ${s.label}`, '', `\`"stage": "${s.id}"\`: ${s.summary}`, '', '| Parameter | Range | Default | |', '| --- | --- | --- | --- |');
    for (const p of s.params) {
      const c = p.curve;
      const unit = p.unit ? ` ${p.unit}` : '';
      const [range, value] = c.type === 'choice' ? [c.options.map((n) => `\`"${n}"\``).join(', '), `\`"${c.options[p.default]}"\``] : [`${p.min} to ${p.max}${unit}`, `${p.default}${unit}`];
      out.push(`| \`${p.id}\` | ${range} | ${value} | ${p.help} |`);
    }
    out.push('');
  }
  return out.join('\n');
}

if (process.argv[1] === fileURLToPath(import.meta.url)) writeFileSync(new URL('../../docs/stages.md', import.meta.url), markdown());
