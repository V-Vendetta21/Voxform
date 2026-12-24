import data from './generated/library.json';

export interface Preset {
  id: string;
  version: string;
  kind: 'voice' | 'soundspace';
  name: string;
  description: string;
  category: string;
  tags: string[];
  stages: string[];
  trace: number[];
}
export interface Curve {
  key: string;
  label: string;
  unit: string;
  help: string;
  min: number;
  max: number;
  values: number[];
}

const library = data as unknown as { engine: string; plain: number[]; presets: Preset[]; timeline: { id: string; anchors: [number, string][]; curves: Curve[]; traces: [number, number[]][] } };

export const { engine, plain, timeline } = library;
export const voices = library.presets.filter((p) => p.kind === 'voice');
export const spaces = library.presets.filter((p) => p.kind === 'soundspace');
export const byId = new Map(library.presets.map((p) => [p.id, p]));

/** The trace of a voice id, or of the Timeline at an age. */
export const traceOf = (voice: string, age: number) => (voice === timeline.id ? timeline.traces.reduce((a, b) => (Math.abs(b[0] - age) < Math.abs(a[0] - age) ? b : a))[1] : (byId.get(voice)?.trace ?? plain));
export const nameOf = (voice: string, age: number) => (voice === timeline.id ? `Timeline ${age}` : (byId.get(voice)?.name ?? 'Your voice'));
