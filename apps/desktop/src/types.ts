/* Mirrors the serialised Rust types in core/ and engine/. */

export type Kind = 'voice' | 'soundspace' | 'timeline';
export type Origin = 'bundled' | 'official' | 'community' | 'user';

export interface Card {
  id: string;
  kind: Kind;
  name: string;
  description: string;
  category: string;
  tags: string[];
  author: string;
  license: string;
  attribution: string | null;
  version: string;
  experimental: boolean;
  origin: Origin;
  pack: string | null;
  stages: string[];
  trace: number[];
}

export interface Ref {
  id: string;
  name: string;
}

export interface Cleanup {
  low_cut: boolean;
  low_cut_hz: number;
  denoise: number;
  gate: boolean;
  gate_db: number;
  eq_low: number;
  eq_mid: number;
  eq_high: number;
  compress: number;
  clarity: boolean;
}

export interface Settings {
  onboarded: boolean;
  audio: {
    running: boolean;
    input: Ref | null;
    input_channel: 'mix' | 'left' | 'right';
    route: Ref | null;
    monitor_device: Ref | null;
    monitor: boolean;
    monitor_level: number;
    latency: 'low' | 'balanced' | 'safe';
    trim_db: number;
    output_db: number;
    sound_level: number;
    bypass: boolean;
    muted: boolean;
    cleanup: Cleanup;
  };
  everywhere: boolean;
  active: { voice: string; intensity: number; age: number; space: string | null; space_intensity: number };
  pins: string[];
  recent: string[];
  overlay: {
    enabled: boolean;
    visible: boolean;
    expanded: boolean;
    click_through: boolean;
    opacity: number;
    size: 'small' | 'medium' | 'large';
    position: [number, number] | null;
  };
  hotkeys: { enabled: boolean; map: Record<string, string> };
  look: { motion: 'system' | 'reduced' | 'full'; high_contrast: boolean; quiet: boolean };
  startup: { with_system: boolean; hidden: boolean; close_to_tray: boolean; resume_audio: boolean };
  updates: { automatic: boolean; channel: 'stable' | 'preview'; last_check: number | null };
}

/** `null` resets a value to its default. */
export type Patch<T> = { [K in keyof T]?: T[K] extends Ref | null ? T[K] : T[K] extends unknown[] ? T[K] : T[K] extends object ? Patch<T[K]> : T[K] | null };

export interface Unit {
  state: 'off' | 'live' | 'waiting';
  device: string | null;
  rate: number | null;
  reason: 'not_found' | 'busy' | 'denied' | 'unsupported' | 'loop' | 'stalled' | 'failed' | null;
  detail: string | null;
}

export interface Snapshot {
  settings: Settings;
  status: { running: boolean; mic: Unit; route: Unit; monitor: Unit; fault: boolean; recoveries: number };
  /** Whether applications that use the default microphone hear Voxform. */
  everywhere: { state: 'off' | 'waiting' | 'changed' } | { state: 'on'; device: string } | { state: 'failed'; message: string };
  library: number;
  sounds: number;
  drafting: boolean;
  shortcut_errors: Record<string, string>;
  notice: string | null;
}

export interface Meters {
  mic: number;
  out: number;
  out_rms: number;
  limiting: number;
  gate_open: boolean;
  load: number;
  gaps: number;
  latency: { total: number; capture: number; buffer: number; processing: number; playback: number };
  playing: number[];
}

export interface Device {
  id: string;
  name: string;
  is_default: boolean;
  virtual_route: string | null;
  capture: string | null;
  loopback: boolean;
  managed: boolean;
}

export interface Param {
  id: string;
  label: string;
  unit: string;
  min: number;
  max: number;
  default: number;
  neutral: number | null;
  curve: { type: 'linear' | 'log' } | { type: 'choice'; options: string[] };
  help: string;
}

export interface Stage {
  id: string;
  label: string;
  summary: string;
  params: Param[];
}

export interface About {
  version: string;
  platform: {
    os: 'windows' | 'macos' | 'linux';
    can_manage: boolean;
    can_be_default: boolean;
    support: 'primary' | 'experimental' | 'untested';
    providers: { name: string; url: string; licence: string; note: string; setup: boolean }[];
  };
  data_dir: string;
  pack_source: string;
  stages: Stage[];
  actions: [string, string, string][];
}

export interface ChainStage {
  stage: string;
  enabled: boolean;
  params: Record<string, number | string>;
}

export interface Preset {
  schema: number;
  kind: Kind;
  id: string;
  version: string;
  name: string;
  description: string;
  category: string;
  tags: string[];
  engine: number;
  author: string;
  license: string;
  attribution?: string;
  experimental?: boolean;
  gain_db: number;
  chain: ChainStage[];
}

export interface Issue {
  at: string;
  message: string;
}

export interface Verification {
  ok: boolean;
  capture: string | null;
  heard_db: number;
  before_db: number;
  message: string;
}

export interface TimelineData {
  id: string;
  anchors: [number, string][];
  curves: { key: string; label: string; unit: string; help: string; min: number; max: number; values: number[] }[];
  traces: [number, number[]][];
}

export interface Sound {
  id: number;
  name: string;
  file: string;
  tags: string[];
  favourite: boolean;
  collection: number | null;
  volume: number;
  start: number;
  end: number;
  route: 'voice' | 'direct' | 'monitor';
  seconds: number;
  overview: number[];
}

export interface BoardData {
  sounds: Sound[];
  collections: { id: number; name: string }[];
}

export interface Release {
  version: string;
  url: string;
  notes: string;
}

export interface Listing {
  id: string;
  version: string;
  title: string;
  published: string;
  notes: string;
  engine: number;
  bytes: number;
  presets: { id: string; kind: Kind; name: string; description: string }[];
}

export interface News {
  index: { packs: Listing[] };
  installed: string[];
  app_update: Release | null;
}

export const NORMAL = 'core.transparent';
export const TIMELINE = 'timeline.decades';
