import { clearMocks } from '@tauri-apps/api/mocks';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { connect } from '../src/api';
import { App } from '../src/App';
import { blank, cannotAdd, changed, initial, moveStage, reduce, startFrom } from '../src/lab';
import { Overlay } from '../src/overlay';
import { resetLab } from '../src/pages/Lab';
import { detent } from '../src/pages/Timeline';
import { comboOf, trouble } from '../src/words';
import { backend, STAGES, type Backend } from './setup';

let b: Backend;
const user = userEvent.setup();
const open = async (change?: (b: Backend) => void) => {
  change?.(b);
  await connect(true);
  render(<App />);
};
const nav = (name: string) => user.click(within(screen.getByRole('navigation')).getByRole('button', { name }));

beforeEach(() => {
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) { this.open = true; };
  b = backend();
  resetLab();
});
afterEach(async () => {
  cleanup();
  // Listeners are removed asynchronously and still need the mocks.
  await new Promise((r) => setTimeout(r));
  clearMocks();
});

describe('Signal strip', () => {
  test('nothing is opened until the user turns it on', async () => {
    await open();
    expect(screen.getByText('Off. No device is open.')).toBeTruthy();
    expect(b.calls.some(([c]) => c === 'patch')).toBe(false);
    await user.click(screen.getByRole('button', { name: /^Voice changer/ }));
    expect(b.last('patch')).toEqual({ patch: { audio: { running: true } } });
  });

  test('tells the truth about the route', async () => {
    await open();
    const live = { state: 'live', device: 'Studio Mic', rate: 48000, reason: null, detail: null } as const;
    const settings = { ...b.snap.settings, audio: { ...b.snap.settings.audio, running: true } };
    await b.push({ settings, status: { ...b.snap.status, running: true, mic: live } });
    expect(screen.getByText('No route chosen. Others do not hear this yet.')).toBeTruthy();
    await b.push({ status: { ...b.snap.status, route: { ...live, state: 'waiting', device: 'CABLE Input', reason: 'not_found' } } });
    expect(screen.getByText(/Route “CABLE Input” is not connected/)).toBeTruthy();
    await b.push({ status: { ...b.snap.status, fault: true } });
    expect(screen.getByText(/switched off to protect your ears/)).toBeTruthy();
  });
});

describe('Voices', () => {
  test('search, categories, selection and pins', async () => {
    await open();
    expect(screen.queryByRole('button', { name: /^Cave/ })).toBeNull();
    await user.type(screen.getByRole('searchbox'), 'robot');
    expect(screen.queryByRole('button', { name: /^Deep/ })).toBeNull();
    await user.click(screen.getByRole('button', { name: /^Android/ }));
    expect(b.last('select')).toEqual({ id: 'core.android' });
    await user.clear(screen.getByRole('searchbox'));
    await user.click(screen.getByRole('button', { name: 'Pin Android' }));
    expect(b.last('patch')).toEqual({ patch: { pins: ['core.deep', 'core.android'] } });
    await user.click(screen.getByRole('button', { name: 'Yours' }));
    expect(screen.getByText(/Voices you build in the Voice Lab/)).toBeTruthy();
  });

  test('a failed command is shown, not swallowed', async () => {
    await open((b) => (b.answers.select = () => Promise.reject('This preset is not installed.')));
    await user.click(screen.getByRole('button', { name: /^Deep/ }));
    expect(await screen.findByText('This preset is not installed.')).toBeTruthy();
  });
});

describe('Timeline', () => {
  test('keyboard, natural position and saving', async () => {
    await open();
    await nav('Timeline');
    const dial = await screen.findByRole('slider', { name: 'Timeline position' });
    dial.focus();
    await user.keyboard('{PageUp}{ArrowRight}');
    await waitFor(() => expect(b.snap.settings.active.age).toBe(41));
    expect(b.snap.settings.active.voice).toBe('timeline.decades');
    expect(dial.getAttribute('aria-valuenow')).toBe('41');
    await user.click(screen.getByRole('button', { name: 'Natural' }));
    await waitFor(() => expect(b.snap.settings.active.age).toBe(30));
    b.answers.save_age = () => 'user.x';
    await user.click(screen.getByRole('button', { name: 'Save as voice' }));
    await user.click(screen.getByRole('button', { name: 'Save voice' }));
    expect(b.last('save_age')).toEqual({ name: 'Natural 30' });
    await waitFor(() => expect(b.snap.settings.pins).toContain('user.x'));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  });

  test('comparing restores the previous bypass state', async () => {
    await open((b) => (b.snap.settings.audio.bypass = true));
    await nav('Timeline');
    const c = await screen.findByRole('button', { name: 'Hold to compare' });
    fireEvent.pointerDown(c);
    fireEvent.pointerUp(c);
    await waitFor(() => expect(b.calls.filter(([n]) => n === 'patch').length).toBe(2));
    expect(b.snap.settings.audio.bypass).toBe(true);
  });

  test('the neutral point has a detent', () => {
    expect([28.5, 31.5, 27, 33].map(detent)).toEqual([30, 30, 27, 33]);
  });
});

describe('Voice Lab', () => {
  const draft = () => b.last('draft')?.preset as { chain: { stage: string; enabled: boolean; params: Record<string, number> }[] } | null | undefined;

  test('opening the page changes nothing; editing is heard at once', async () => {
    await open((b) => (b.snap.settings.active.voice = 'core.deep'));
    await nav('Voice Lab');
    await waitFor(() => expect((screen.getByRole('textbox', { name: 'Name' }) as HTMLInputElement).value).toBe('Deep copy'));
    expect(draft()).toBeUndefined();
    expect(screen.getByRole('switch', { name: 'Voice on' }).getAttribute('aria-checked')).toBe('true');
    fireEvent.change(screen.getByRole('slider', { name: 'Pitch' }), { target: { value: '750' } });
    await waitFor(() => expect(draft()?.chain[0].params.pitch).toBeCloseTo(12, 0));
    await user.click(screen.getByRole('button', { name: 'Undo' }));
    await waitFor(() => expect(screen.getByRole('slider', { name: 'Pitch' }).getAttribute('aria-valuetext')).toBe('-3.0 st'));
    await user.click(screen.getByRole('button', { name: 'Redo' }));
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(b.last('save_preset')).toMatchObject({ select: true, preset: { name: 'Deep copy', attribution: 'Based on Deep by Voxform (CC0-1.0)' } });
    await nav('Voices');
    await waitFor(() => expect(draft()).toBeNull());
  });

  test('stages can be added, moved, switched off and removed', async () => {
    await open();
    await nav('Voice Lab');
    await user.click(screen.getByRole('button', { name: 'Add stage' }));
    expect((screen.getByRole('button', { name: /^Voice Only one/ }) as HTMLButtonElement).disabled).toBe(true);
    await user.click(screen.getByRole('button', { name: /^Drive/ }));
    await waitFor(() => expect(draft()?.chain.map((c) => c.stage)).toEqual(['voice', 'drive']));
    screen.getByRole('button', { name: 'Drive' }).focus();
    await user.keyboard('{Alt>}{ArrowUp}{/Alt}');
    await waitFor(() => expect(draft()?.chain.map((c) => c.stage)).toEqual(['drive', 'voice']));
    await user.click(screen.getByRole('switch', { name: 'Drive on' }));
    await waitFor(() => expect(draft()?.chain[0].enabled).toBe(false));
    await user.click(screen.getByRole('button', { name: 'Remove Drive' }));
    await waitFor(() => expect(draft()?.chain).toHaveLength(1));
  });

  test('broken JSON is explained and never sent', async () => {
    await open();
    await nav('Voice Lab');
    await user.click(screen.getByRole('button', { name: 'Show as JSON' }));
    const box = screen.getByRole('textbox', { name: 'Preset as JSON' });
    const before = b.calls.length;
    fireEvent.change(box, { target: { value: '{ "chain": ' } });
    expect(screen.queryByText(/^Valid/)).toBeNull();
    expect(b.calls.slice(before).some(([c]) => c === 'draft')).toBe(false);
  });
});

describe('Lab document', () => {
  test('one slider movement is one undo step', () => {
    let s = initial(blank());
    for (const gain_db of [1, 2, 3]) s = reduce(s, { type: 'edit', doc: { ...s.doc, gain_db }, group: 'gain' });
    s = reduce(s, { type: 'settle' });
    s = reduce(s, { type: 'edit', doc: { ...s.doc, gain_db: 5 }, group: 'gain' });
    expect(s.past).toHaveLength(2);
    s = reduce(reduce(s, { type: 'undo' }), { type: 'undo' });
    expect(changed(s)).toBe(false);
    expect(reduce(s, { type: 'undo' })).toBe(s);
    expect(reduce(reduce(s, { type: 'redo' }), { type: 'redo' }).doc.gain_db).toBe(5);
  });

  test('copies credit their source, own presets are edited in place', () => {
    const p = { ...blank(), id: 'core.deep', name: 'Deep', author: 'A', license: 'MIT' };
    expect(startFrom(p)).toMatchObject({ id: 'draft.voice', name: 'Deep copy', author: 'You', attribution: 'Based on Deep by A (MIT)' });
    const own = { ...p, id: 'user.x' };
    expect(startFrom(own)).toEqual(own);
  });

  test('limits match the engine', () => {
    const p = { ...blank(), chain: ['voice', 'reverb', 'reverb'].map((stage) => ({ stage, enabled: true, params: {} })) };
    expect(STAGES.map((s) => !cannotAdd(p, s.id, 12))).toEqual([false, true, false]);
    expect(cannotAdd(p, 'drive', 3)).toMatch(/up to 3/);
    expect(moveStage(p, 0, 9)).toBe(p);
    expect(moveStage(p, 0, 2).chain.map((c) => c.stage)).toEqual(['reverb', 'reverb', 'voice']);
  });
});

describe('Settings', () => {
  test('a shortcut is recorded and refused with a reason', async () => {
    await open((b) => (b.answers.set_shortcut = () => Promise.reject('Ctrl+Shift+F9 is already used for "Bypass on or off".')));
    await nav('Settings');
    await user.click(screen.getByRole('button', { name: 'Shortcuts' }));
    await user.click(screen.getByRole('button', { name: 'Shortcut for Mute: none' }));
    expect(b.last('capture_shortcut')).toEqual({ active: true });
    fireEvent.keyDown(window, { code: 'ControlLeft', ctrlKey: true });
    fireEvent.keyDown(window, { code: 'F9', ctrlKey: true, shiftKey: true });
    expect(await screen.findByText(/already used for/)).toBeTruthy();
    expect(b.last('set_shortcut')).toEqual({ action: 'mute', combo: 'Ctrl+Shift+F9' });
    expect(b.last('capture_shortcut')).toEqual({ active: false });
  });

  test('a missing cable leads to honest instructions', async () => {
    await open();
    await nav('Settings');
    expect(await screen.findByText(/No virtual cable was found/)).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'www.vb-cable.com' }));
    expect(b.last('open_link')).toEqual({ url: 'https://vb-audio.com/Cable/' });
    await user.click(screen.getByRole('button', { name: 'Voicemeeter' }));
    expect(b.last('open_link')).toEqual({ url: 'https://vb-audio.com/Voicemeeter/' });
    expect((screen.getByRole('button', { name: 'Test the route' }) as HTMLButtonElement).disabled).toBe(true);
  });
});

describe('All applications', () => {
  const cable = { id: 'c', name: 'Speakers (VB-Audio Virtual Cable)', is_default: false, virtual_route: 'VB-CABLE', capture: 'CABLE Output', loopback: false, managed: false };

  test('the cable is set up only on request, and a restart is explained', async () => {
    let finish = (_: boolean) => {};
    await open((b) => (b.answers.set_up_cable = () => new Promise((r) => (finish = r))));
    await nav('Settings');
    const start = await screen.findByRole('button', { name: 'Set up VB-CABLE' });
    expect(b.last('set_up_cable')).toBeUndefined();
    await user.click(start);
    expect(await screen.findByText(/choose “Install Driver”/)).toBeTruthy();
    expect((screen.getByRole('button', { name: 'Waiting for the setup…' }) as HTMLButtonElement).disabled).toBe(true);
    finish(false);
    expect(await screen.findByText(/restart your computer/)).toBeTruthy();
    b.answers.devices = () => ({ inputs: [], outputs: [cable] });
    await user.click(screen.getByRole('button', { name: 'Set up VB-CABLE' }));
    finish(true);
    expect(await screen.findByText(/VB-CABLE is ready/)).toBeTruthy();
    expect(screen.queryByText(/No virtual cable was found/)).toBeNull();
  });

  test('the switch says what is really the case', async () => {
    await open();
    await nav('Settings');
    await user.click(await screen.findByRole('switch', { name: /Use Voxform in all applications/ }));
    expect(b.last('patch')).toEqual({ patch: { everywhere: true } });
    await b.push({ everywhere: { state: 'waiting' } });
    expect(screen.getByText('Starts when you turn the voice changer on.')).toBeTruthy();
    await b.push({ everywhere: { state: 'on', device: 'CABLE Output' } });
    expect(screen.getByText(/now use “CABLE Output”/)).toBeTruthy();
    await b.push({ everywhere: { state: 'changed' } });
    // Next to the switch, and above the strip on every page.
    expect(screen.getAllByText(/may hear your real voice/)).toHaveLength(2);
    await nav('Voices');
    expect(screen.getByText(/may hear your real voice/)).toBeTruthy();
  });
});

test('first start asks before it opens the microphone, and can be skipped', async () => {
  await open((b) => (b.snap.settings.onboarded = false));
  expect(b.calls.some(([c]) => c === 'patch')).toBe(false);
  await user.click(screen.getByRole('button', { name: 'Turn on the microphone' }));
  expect(b.last('patch')).toEqual({ patch: { audio: { running: true } } });
  for (const _ of [1, 2]) await user.click(screen.getByRole('button', { name: 'Skip this step' }));
  await user.click(screen.getByRole('button', { name: 'Skip the test' }));
  await user.click(screen.getByRole('button', { name: 'Start using Voxform' }));
  expect(await screen.findByRole('navigation')).toBeTruthy();
});

test('overlay switches voices and opens the Control Center', async () => {
  b.snap.settings.overlay = { ...b.snap.settings.overlay, enabled: true, expanded: true };
  await connect(false);
  render(<Overlay />);
  await user.click(screen.getByRole('button', { name: 'Deep' }));
  expect(b.last('select')).toEqual({ id: 'core.deep' });
  await user.click(screen.getByRole('button', { name: 'Next voice' }));
  expect(b.last('action')).toEqual({ name: 'next' });
  await user.click(screen.getByRole('button', { name: 'Control Center' }));
  expect(b.last('open_control')).toBeTruthy();
});

test('diagnostics name devices and nothing private', async () => {
  await connect(true);
  render(<App />);
  await user.click(screen.getByRole('button', { name: 'Settings' }));
  await user.click(screen.getByRole('button', { name: 'About' }));
  await user.click(screen.getByRole('button', { name: 'Copy diagnostics' }));
  expect(await screen.findByText(/^Copied/)).toBeTruthy();
  const text = await navigator.clipboard.readText();
  expect(text).toMatch(/^Voxform .+\nMicrophone: /);
  expect(text).toContain('Buffering: balanced');
  expect(text).not.toContain('/data');
});

test('words', () => {
  expect(comboOf({ ctrlKey: true, shiftKey: true, altKey: false, metaKey: false, code: 'KeyM' })).toBe('Ctrl+Shift+KeyM');
  expect(comboOf({ ctrlKey: true, shiftKey: false, altKey: false, metaKey: false, code: 'ControlLeft' })).toBeNull();
  expect(trouble('Route', { state: 'live', device: 'x', rate: 1, reason: null, detail: null })).toBeNull();
  vi.useRealTimers();
});
