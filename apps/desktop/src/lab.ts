import type { ChainStage, Preset } from './types';

/** The document being edited, with its history. Pure, so it can be tested without a window. */
export interface LabState {
  doc: Preset;
  past: Preset[];
  future: Preset[];
  /** Groups the small steps of one slider movement into a single undo step. */
  group: string | null;
  saved: Preset;
}

export type LabAction =
  | { type: 'open'; doc: Preset }
  | { type: 'saved'; id: string }
  | { type: 'edit'; doc: Preset; group?: string }
  | { type: 'settle' }
  | { type: 'undo' }
  | { type: 'redo' };

export const blank = (): Preset => ({
  schema: 1,
  kind: 'voice',
  id: 'draft.voice',
  version: '1.0.0',
  name: 'Untitled',
  description: '',
  category: 'custom',
  tags: [],
  engine: 1,
  author: 'You',
  license: 'CC0-1.0',
  gain_db: 0,
  chain: [{ stage: 'voice', enabled: true, params: {} }],
});

/** The user's own preset is edited in place; everything else becomes a copy with its source noted. */
export function startFrom(raw: Preset): Preset {
  // Files leave out what has its default value.
  const p: Preset = { ...raw, tags: raw.tags ?? [], gain_db: raw.gain_db ?? 0, chain: raw.chain.map((c) => ({ stage: c.stage, enabled: c.enabled !== false, params: c.params ?? {} })) };
  if (p.id.startsWith('user.')) return p;
  const name = `${p.name} copy`.slice(0, 32);
  return { ...p, id: 'draft.voice', version: '1.0.0', name, author: 'You', attribution: `Based on ${p.name} by ${p.author} (${p.license})`, experimental: undefined };
}

export const initial = (doc: Preset): LabState => ({ doc, saved: doc, past: [], future: [], group: null });

export function reduce(s: LabState, a: LabAction): LabState {
  switch (a.type) {
    case 'open':
      return initial(a.doc);
    case 'saved': {
      const doc = { ...s.doc, id: a.id };
      return { ...s, doc, saved: doc, group: null };
    }
    case 'edit':
      if (a.group && a.group === s.group) return { ...s, doc: a.doc, future: [] };
      return { ...s, doc: a.doc, past: [...s.past.slice(-99), s.doc], future: [], group: a.group ?? null };
    case 'settle':
      return { ...s, group: null };
    case 'undo':
      return s.past.length ? { ...s, doc: s.past[s.past.length - 1], past: s.past.slice(0, -1), future: [s.doc, ...s.future], group: null } : s;
    case 'redo':
      return s.future.length ? { ...s, doc: s.future[0], past: [...s.past, s.doc], future: s.future.slice(1), group: null } : s;
  }
}

export const changed = (s: LabState) => JSON.stringify(s.doc) !== JSON.stringify(s.saved);

export function editStage(p: Preset, i: number, part: Partial<ChainStage>): Preset {
  return { ...p, chain: p.chain.map((s, k) => (k === i ? { ...s, ...part } : s)) };
}

export function moveStage(p: Preset, from: number, to: number): Preset {
  if (to < 0 || to >= p.chain.length || from === to) return p;
  const chain = [...p.chain];
  chain.splice(to, 0, ...chain.splice(from, 1));
  return { ...p, chain };
}

/** Why a stage cannot be added, or null. Same limits as the engine's validator. */
export function cannotAdd(p: Preset, stage: string, max: number): string | null {
  const n = p.chain.filter((s) => s.stage === stage).length;
  if (p.chain.length >= max) return `A chain holds up to ${max} stages.`;
  if (stage === 'voice' && n) return 'Only one Voice stage is possible. Use its layers for more voices.';
  if (stage === 'reverb' && n > 1) return 'Two reverbs are the limit.';
  return null;
}
