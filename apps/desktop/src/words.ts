import type { Card, Settings, Snapshot, Unit } from './types';

const REASONS: Record<NonNullable<Unit['reason']>, string> = {
  not_found: 'is not connected. Voxform picks it up again as soon as it is back.',
  busy: 'is used exclusively by another application.',
  denied: 'could not be opened because access is blocked. Allow microphone access for desktop apps in your system settings.',
  unsupported: 'does not offer an audio format Voxform can use.',
  loop: 'would feed Voxform back into itself. Choose another device.',
  stalled: 'stopped responding. Voxform keeps trying.',
  failed: 'could not be opened. Voxform keeps trying.',
};

/** Full sentence about a device that should work but does not. */
export function trouble(what: 'Microphone' | 'Route' | 'Headphones', u: Unit): string | null {
  if (u.state !== 'waiting') return null;
  const name = u.device ? `${what} “${u.device}”` : `The ${what.toLowerCase()}`;
  return `${name} ${REASONS[u.reason ?? 'failed']}`;
}

export function everywhereNote({ settings, everywhere: e }: Snapshot): string {
  switch (e.state) {
    case 'on':
      return `On. Applications set to the default microphone now use “${e.device}”.`;
    case 'waiting':
      return settings.audio.running ? 'Starts as soon as the route is open.' : 'Starts when you turn the voice changer on.';
    case 'changed':
      return 'Another default microphone was chosen in the system settings, so applications may hear your real voice. Switch “Use Voxform in all applications” off and on to go back.';
    case 'failed':
      return e.message;
    default:
      return '';
  }
}

export function headline(s: Snapshot): string {
  const { audio } = s.settings;
  if (!audio.running) return 'Off. No device is open.';
  if (s.status.mic.state !== 'live') return 'Waiting for the microphone';
  if (audio.muted) return 'Muted. Others hear nothing.';
  if (s.status.route.state !== 'live') return audio.route ? 'Waiting for the route' : 'No route chosen. Others do not hear this yet.';
  if (audio.bypass) return 'Bypassed. Others hear your own voice.';
  return 'Live';
}

export const cleanupOn = (c: Settings['audio']['cleanup']) =>
  c.denoise > 0 || c.gate || c.clarity || c.compress > 0 || c.eq_low !== 0 || c.eq_mid !== 0 || c.eq_high !== 0;

export const CATEGORIES: Record<string, string> = {
  natural: 'Natural',
  character: 'Character',
  synthetic: 'Synthetic',
  cinematic: 'Cinematic',
  utility: 'Utility',
  timeline: 'Timeline',
  rooms: 'Rooms',
  devices: 'Devices',
  fiction: 'Fiction',
  custom: 'Custom',
};

export const categoryName = (c: string) => CATEGORIES[c] ?? c.charAt(0).toUpperCase() + c.slice(1);

export const ORIGINS: Record<Card['origin'], string> = {
  bundled: 'Included with Voxform',
  official: 'Voxform pack',
  community: 'Community pack, not reviewed',
  user: 'Made by you',
};

/** Browser key event to the notation the backend normalises. */
export function comboOf(e: { ctrlKey: boolean; shiftKey: boolean; altKey: boolean; metaKey: boolean; code: string }): string | null {
  if (/^(Control|Shift|Alt|Meta|OS)/.test(e.code) || !e.code) return null;
  return [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Super', e.code].filter(Boolean).join('+');
}
