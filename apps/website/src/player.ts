/* The demo: a clip or the visitor's microphone, through the engine, to the speakers. It starts only when
   somebody presses a button, and stopping it closes the microphone at once. */

import { useSyncExternalStore } from 'react';
import { timeline } from './library';

export type Source = 'clip' | 'mic';
export interface Demo {
  state: 'off' | 'starting' | 'on';
  source: Source;
  voice: string;
  age: number;
  space: string;
  bypass: boolean;
  error: string | null;
}

const initial: Demo = { state: 'off', source: 'clip', voice: 'core.android', age: 70, space: '', bypass: false, error: null };
let demo = initial;
const listeners = new Set<() => void>();
const set = (next: Partial<Demo>) => {
  demo = { ...demo, ...next };
  listeners.forEach((l) => l());
};
const subscribe = (l: () => void) => (listeners.add(l), () => void listeners.delete(l));
export const useDemo = () =>
  useSyncExternalStore(
    subscribe,
    () => demo,
    () => initial,
  );

/** Loudness before and after the engine, newest first. One entry is four audio blocks, about 11 ms. */
export const HISTORY = 400;
export const history = { before: new Float32Array(HISTORY), after: new Float32Array(HISTORY) };

const load = async (url: string) => {
  const r = await fetch(url);
  if (!r.ok) throw new Error(`${url} ${r.status}`);
  return r.arrayBuffer();
};
let bytes: Promise<ArrayBuffer> | null = null;
let running: { ctx: AudioContext; node?: AudioWorkletNode; gain?: GainNode; stream?: MediaStream } | null = null;

const NO_MIC: Record<string, string> = {
  NotAllowedError: 'The browser did not allow the microphone. You can change that in the address bar.',
  NotFoundError: 'No microphone was found.',
  NotReadableError: 'Another application is using the microphone.',
};

export async function start(source: Source) {
  stop();
  if (!('AudioWorkletNode' in window) || !('WebAssembly' in window)) return set({ error: 'This browser cannot run the demo. It needs AudioWorklet and WebAssembly.' });
  set({ state: 'starting', source, error: null });
  // Created right away, while the browser still sees the button press.
  const ctx = new AudioContext({ sampleRate: 48_000, latencyHint: 'interactive' });
  const mine = (running = { ctx } as NonNullable<typeof running>);
  const current = () => running === mine;
  try {
    if (source === 'mic') {
      if (!navigator.mediaDevices?.getUserMedia) throw new DOMException('', 'NotFoundError');
      // The browser's own effects are made for plain calls and would fight with the engine.
      mine.stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false } });
      if (!current()) return mine.stream.getTracks().forEach((t) => t.stop());
      mine.stream.getTracks().forEach((t) => (t.onended = () => current() && stop()));
    }
    bytes ??= load('/engine/voxform.wasm').catch((e) => {
      bytes = null;
      throw e;
    });
    const [wasm, , clip] = await Promise.all([bytes, ctx.audioWorklet.addModule('/engine/worklet.js'), source === 'clip' ? load('/audio/peacock-and-crane.mp3').then((b) => ctx.decodeAudioData(b)) : null]);
    if (!current()) return;
    const { voice, age, space, bypass } = demo;
    const node = (mine.node = new AudioWorkletNode(ctx, 'voxform', { outputChannelCount: [2], processorOptions: { bytes: wasm, voice, age, space, bypass } }));
    node.onprocessorerror = () => current() && (stop(), set({ error: 'The demo stopped because of an error in the browser.' }));
    node.port.onmessage = ({ data: [a, b] }: MessageEvent<[number, number]>) => {
      history.before.copyWithin(1, 0);
      history.after.copyWithin(1, 0);
      history.before[0] = a;
      history.after[0] = b;
    };
    const gain = (mine.gain = new GainNode(ctx, { gain: 0 }));
    gain.gain.setTargetAtTime(1, ctx.currentTime, 0.02);
    node.connect(gain).connect(ctx.destination);
    if (clip) {
      const player = new AudioBufferSourceNode(ctx, { buffer: clip, loop: true });
      player.connect(node);
      player.start();
    } else ctx.createMediaStreamSource(mine.stream!).connect(node);
    await ctx.resume();
    if (current()) set({ state: 'on' });
  } catch (e) {
    if (!current()) return;
    stop();
    set({ error: e instanceof DOMException && source === 'mic' ? (NO_MIC[e.name] ?? 'The microphone could not be opened.') : 'The demo could not be loaded. Check your connection and try again.' });
  }
}

export function stop() {
  const r = running;
  running = null;
  if (demo.state !== 'off') set({ state: 'off' });
  if (!r) return;
  // The microphone goes first, without waiting for the fade.
  r.stream?.getTracks().forEach((t) => t.stop());
  r.gain?.gain.setTargetAtTime(0, r.ctx.currentTime, 0.012);
  setTimeout(() => {
    r.node?.port.postMessage({ end: true });
    void r.ctx.close();
    if (!running) (history.before.fill(0), history.after.fill(0));
  }, 80);
}

export const clearError = () => set({ error: null });

function change(next: Partial<Pick<Demo, 'voice' | 'age' | 'space' | 'bypass'>>) {
  set(next);
  running?.node?.port.postMessage(next.age !== undefined || next.voice !== undefined ? { ...next, voice: demo.voice, age: demo.age } : next);
}
export const setBypass = (bypass: boolean) => change({ bypass });
export const setVoice = (voice: string) => change({ voice, bypass: false });
export const setSpace = (space: string) => change({ space, bypass: false });
export const setAge = (age: number) => change({ voice: timeline.id, age, bypass: false });

/** For lists: choose something and let it be heard. */
export function hear(choose: () => void) {
  choose();
  if (demo.state === 'off') void start('clip');
}
if (typeof window !== 'undefined') window.addEventListener('pagehide', stop);
