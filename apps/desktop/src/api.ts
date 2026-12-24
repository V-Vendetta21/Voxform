import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import type { About, BoardData, Card, Meters, News, Patch, Settings, Snapshot } from './types';

/** Runs a command. Failures are shown to the user and also returned as `undefined`. */
export async function call<T = void>(name: string, args?: Record<string, unknown>): Promise<T | undefined> {
  try {
    return await invoke<T>(name, args);
  } catch (e) {
    report(String(e));
    return undefined;
  }
}

export const patch = (p: Patch<Settings>) => call('patch', { patch: p });
export const action = (name: string) => call('action', { name });
export const select = (id: string) => call('select', { id });

/* ---- State pushed by the backend ---- */

export interface Problem {
  id: number;
  text: string;
  good?: boolean;
}

interface State {
  snap: Snapshot;
  about: About;
  cards: Card[];
  board: BoardData;
  news: News | null;
  problems: Problem[];
}

let state: State | null = null;
const listeners = new Set<() => void>();

function set(part: Partial<State>) {
  state = { ...state!, ...part };
  listeners.forEach((l) => l());
}

let nextProblem = 1;

/** Shows a message until it is dismissed or, for good news, for a few seconds. */
export function report(text: string, good = false) {
  if (!state) return;
  const p = { id: nextProblem++, text, good };
  set({ problems: [...state.problems.filter((x) => x.text !== text), p].slice(-3) });
  setTimeout(() => dismiss(p.id), good ? 4000 : 12000);
}

export const dismiss = (id: number) => state?.problems.some((p) => p.id === id) && set({ problems: state.problems.filter((p) => p.id !== id) });
export const setNews = (news: News) => set({ news });

/** Loads everything once, then keeps it current. Resolves when the interface can be drawn. */
export async function connect(full: boolean) {
  const [snap, about, cards, board, news] = await Promise.all([
    invoke<Snapshot>('snapshot'),
    invoke<About>('about'),
    invoke<Card[]>('cards'),
    full ? invoke<BoardData>('board') : { sounds: [], collections: [] },
    full ? invoke<News>('news') : null,
  ]);
  state = { snap, about, cards, board, news, problems: [] };
  await listen<Snapshot>('state', async ({ payload }) => {
    const old = state!.snap;
    set({ snap: payload });
    if (payload.library !== old.library) set({ cards: await invoke<Card[]>('cards') });
    if (full && payload.sounds !== old.sounds) set({ board: await invoke<BoardData>('board') });
  });
  // Sent to visible windows only, so listen for this window's own copy.
  await getCurrentWebviewWindow().listen<Meters>('meters', ({ payload }) => meterListeners.forEach((l) => l(payload)));
  if (full) {
    await listen<string>('problem', ({ payload }) => report(payload));
    await listen<News>('news', ({ payload }) => setNews(payload));
  }
}

const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => void listeners.delete(l);
};

export function useApp<T>(pick: (s: State) => T): T {
  return useSyncExternalStore(subscribe, () => pick(state!));
}

export const useSettings = () => useApp((s) => s.snap.settings);
export const useCard = (id: string | null | undefined) => useApp((s) => s.cards.find((c) => c.id === id));

/* ---- Meters: 25 times a second, so they bypass React ---- */

const meterListeners = new Set<(m: Meters) => void>();

export function useMeters(fn: (m: Meters) => void) {
  const f = useRef(fn);
  f.current = fn;
  useEffect(() => {
    const l = (m: Meters) => f.current(m);
    meterListeners.add(l);
    return () => void meterListeners.delete(l);
  }, []);
}

/** React state fed from meters, updated only when the picked value changes. */
export function useMeterValue<T extends string | number | boolean>(pick: (m: Meters) => T, initial: T): T {
  const [v, setV] = useState(initial);
  useMeters((m) => setV(pick(m)));
  return v;
}

/** Level in dBFS mapped to 0..1 for display; -60 dBFS is the left end. */
export const level = (linear: number) => (linear > 0.001 ? Math.min(1, 1 + (20 * Math.log10(linear)) / 60) : 0);

/* ---- Continuous controls ---- */

/** Sends at most one call at a time and always sends the last value. */
export function useCoalesced<T>(send: (v: T) => Promise<unknown>) {
  const s = useRef<{ busy: boolean; next: { v: T } | null; send: (v: T) => Promise<unknown> }>({ busy: false, next: null, send });
  s.current.send = send;
  return useRef(async (v: T) => {
    const c = s.current;
    c.next = { v };
    if (c.busy) return;
    c.busy = true;
    while (c.next) {
      const { v } = c.next;
      c.next = null;
      await c.send(v);
    }
    c.busy = false;
  }).current;
}

/** Follows the backend's value, but shows the user's own movement without waiting for it. */
export function useLive<T>(value: T, send: (v: T) => Promise<unknown>): [T, (v: T) => void] {
  const [local, setLocal] = useState<{ v: T } | null>(null);
  const push = useCoalesced(send);
  const moves = useRef(0);
  return [
    local ? local.v : value,
    (v) => {
      const n = ++moves.current;
      setLocal({ v });
      void push(v).then(() => setTimeout(() => n === moves.current && setLocal(null), 150));
    },
  ];
}
