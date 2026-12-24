import { mockIPC, mockWindows } from '@tauri-apps/api/mocks';
import { act } from '@testing-library/react';
import type { Card, Param, Settings, Snapshot, Stage } from '../src/types';

/* A stand-in for the Rust side, for tests only. It keeps settings, answers queries and records
   commands. Its merge follows the same rule as the backend: null resets. */

const param = (p: Partial<Param> & { id: string }): Param => ({ label: p.id, unit: '', min: 0, max: 1, default: 0, neutral: 0, curve: { type: 'linear' }, help: `About ${p.id}`, ...p });

export const STAGES: Stage[] = [
  { id: 'voice', label: 'Voice', summary: 'Pitch and body', params: [param({ id: 'pitch', label: 'Pitch', unit: 'st', min: -24, max: 24 }), param({ id: 'formant', label: 'Formant', unit: 'st', min: -12, max: 12 })] },
  { id: 'drive', label: 'Drive', summary: 'Grit', params: [param({ id: 'drive', label: 'Drive', unit: 'dB', max: 40 }), param({ id: 'shape', label: 'Shape', curve: { type: 'choice', options: ['soft', 'hard'] } })] },
  { id: 'reverb', label: 'Reverb', summary: 'Room', params: [param({ id: 'decay', label: 'Decay', unit: 's', min: 0.1, max: 10, default: 1, neutral: null, curve: { type: 'log' } })] },
];

const card = (id: string, name: string, over: Partial<Card> = {}): Card => ({
  id,
  name,
  kind: 'voice',
  description: `${name} voice`,
  category: 'natural',
  tags: ['low'],
  author: 'Voxform',
  license: 'CC0-1.0',
  attribution: null,
  version: '1.0.0',
  experimental: false,
  origin: 'bundled',
  pack: null,
  stages: ['voice'],
  trace: Array(over.kind === 'soundspace' ? 192 : 96).fill(10),
  ...over,
});

export const CARDS = [
  card('core.transparent', 'Transparent', { category: 'utility' }),
  card('core.deep', 'Deep'),
  card('core.android', 'Android', { category: 'synthetic', tags: ['robot'] }),
  card('timeline.decades', 'Decades', { kind: 'timeline', category: 'timeline' }),
  card('space.cave', 'Cave', { kind: 'soundspace', category: 'rooms' }),
];

const off = { state: 'off', device: null, rate: null, reason: null, detail: null } as const;

export function snapshot(): Snapshot {
  return {
    settings: {
      onboarded: true,
      audio: {
        running: false, input: null, input_channel: 'mix', route: null, monitor_device: null, monitor: false, monitor_level: 0.7, latency: 'balanced', trim_db: 0, output_db: 0, sound_level: 0.8, bypass: false, muted: false,
        cleanup: { low_cut: true, low_cut_hz: 80, denoise: 0, gate: false, gate_db: -48, eq_low: 0, eq_mid: 0, eq_high: 0, compress: 0, clarity: false },
      },
      everywhere: false,
      active: { voice: 'core.transparent', intensity: 1, age: 30, space: null, space_intensity: 1 },
      pins: ['core.deep'],
      recent: [],
      overlay: { enabled: false, visible: true, expanded: false, click_through: false, opacity: 0.95, size: 'medium', position: null },
      hotkeys: { enabled: true, map: { bypass: 'Ctrl+Shift+F9' } },
      look: { motion: 'system', high_contrast: false, quiet: false },
      startup: { with_system: false, hidden: false, close_to_tray: true, resume_audio: true },
      updates: { automatic: false, channel: 'stable', last_check: null },
    },
    status: { running: false, mic: off, route: off, monitor: off, fault: false, recoveries: 0 },
    everywhere: { state: 'off' },
    library: 1,
    sounds: 1,
    drafting: false,
    shortcut_errors: {},
    notice: null,
  };
}

type Json = Record<string, unknown>;
function merge(a: Json, p: Json): Json {
  const out = { ...a };
  for (const [k, v] of Object.entries(p)) out[k] = v && typeof v === 'object' && !Array.isArray(v) && a[k] && typeof a[k] === 'object' ? merge(a[k] as Json, v as Json) : v;
  return out;
}

export interface Backend {
  calls: [string, Json][];
  snap: Snapshot;
  answers: Record<string, (args: Json) => unknown>;
  push: (s?: Partial<Snapshot>) => Promise<void>;
  emit: (event: string, payload: unknown) => Promise<void>;
  last: (name: string) => Json | undefined;
}

export function backend(label = 'main'): Backend {
  const b = { calls: [], snap: snapshot(), answers: {} } as unknown as Backend;
  const handlers: { event: string; handler: number }[] = [];
  const internals = () => (window as unknown as { __TAURI_INTERNALS__: { runCallback: (id: number, e: unknown) => void } }).__TAURI_INTERNALS__;
  const fire = (event: string, payload: unknown) => handlers.filter((h) => h.event === event).forEach((h) => internals().runCallback(h.handler, { event, id: 1, payload }));
  b.emit = (event, payload) => act(async () => fire(event, payload));
  b.push = async (part = {}) => {
    b.snap = { ...b.snap, ...part };
    await b.emit('state', b.snap);
  };
  b.last = (name) => b.calls.filter((c) => c[0] === name).at(-1)?.[1];
  mockWindows(label);
  // The mocks package leaves this part out.
  Object.assign(window, { __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} } });
  mockIPC(async (cmd, raw) => {
    const args = (raw ?? {}) as Json;
    if (cmd === 'plugin:event|listen') return handlers.push(args as never);
    if (cmd.startsWith('plugin:')) return null;
    b.calls.push([cmd, args]);
    if (b.answers[cmd]) return b.answers[cmd](args);
    const change = (p: Json) => {
      b.snap = { ...b.snap, settings: merge(b.snap.settings as unknown as Json, p) as unknown as Settings };
      // Not wrapped in act(): this happens inside a command, and acts must not overlap.
      fire('state', b.snap);
    };
    switch (cmd) {
      case 'snapshot':
        return b.snap;
      case 'about':
        return { version: '0.1.0', platform: { os: 'windows', can_manage: false, can_be_default: true, support: 'primary', providers: [{ name: 'VB-CABLE', url: 'https://vb-audio.com/Cable/', licence: 'Donationware', note: '', setup: true }, { name: 'Voicemeeter', url: 'https://vb-audio.com/Voicemeeter/', licence: 'Donationware', note: '', setup: false }] }, data_dir: '/data', pack_source: 'https://example.invalid/', stages: STAGES, actions: [['bypass', 'Bypass on or off', 'Ctrl+Shift+F9'], ['mute', 'Mute', 'Ctrl+Shift+F10']] };
      case 'cards':
        return CARDS;
      case 'board':
        return { sounds: [], collections: [] };
      case 'news':
        return { index: { packs: [] }, installed: [], app_update: null };
      case 'devices':
        return { inputs: [{ id: 'm', name: 'Studio Mic', is_default: true, virtual_route: null, capture: null, loopback: false, managed: false }], outputs: [] };
      case 'patch':
        return change(args.patch as Json);
      case 'select':
        return change({ active: String(args.id).startsWith('space') ? { space: args.id } : { voice: args.id } });
      case 'preset':
        return { schema: 1, kind: 'voice', id: String(args.id), version: '1.0.0', name: 'Deep', description: '', category: 'natural', tags: [], engine: 1, author: 'Voxform', license: 'CC0-1.0', gain_db: 0, chain: [{ stage: 'voice', params: { pitch: -3 } }] };
      case 'draft':
        return [];
      case 'measure':
        return { cpu: 0.01, latency_ms: 12 };
      case 'trace':
        return Array(96).fill(0);
      case 'save_preset':
        return 'user.deep-copy';
      case 'timeline':
        return {
          id: 'timeline.decades',
          anchors: [[10, 'Child'], [30, 'Natural'], [100, 'Ancient']],
          curves: [{ key: 'voice.pitch', label: 'Pitch', unit: 'st', help: 'How high', min: -24, max: 24, values: Array.from({ length: 91 }, (_, i) => (20 - i) / 10) }],
          traces: Array.from({ length: 19 }, (_, i) => [10 + i * 5, Array(96).fill(i)]),
        };
      default:
        return null;
    }
  });
  return b;
}
