import { useCallback, useEffect, useState } from 'react';
import { call, patch, report, useApp, useSettings } from './api';
import type { Device, Ref, Verification } from './types';
import { Button, cx, Toggle } from './ui';
import { everywhereNote } from './words';

export interface Devices {
  inputs: Device[];
  outputs: Device[];
}

/** The device list, reloaded whenever a stream opens, closes or fails. */
export function useDevices(): [Devices | undefined, () => Promise<void>] {
  const [d, setD] = useState<Devices>();
  const st = useApp((a) => a.snap.status);
  const key = [st.mic, st.route, st.monitor].map((u) => u.state + u.device).join();
  const load = useCallback(async () => {
    const list = await call<Devices>('devices');
    if (list) setD(list);
  }, []);
  useEffect(() => void load(), [load, key]);
  return [d, load];
}

function Choice({ label, list, value, none, onChange }: { label: string; list: { group: string; items: Device[] }[]; value: Ref | null; none: string; onChange: (r: Ref | null) => void }) {
  const all = list.flatMap((g) => g.items);
  // Windows changes ids when a driver is reinstalled; the name still identifies the device.
  const found = value && (all.find((d) => d.id === value.id) ?? all.find((d) => d.name === value.name));
  return (
    <label className="field">
      {label}
      <select
        value={value ? (found?.id ?? 'missing') : ''}
        onChange={(e) => {
          const d = all.find((x) => x.id === e.target.value);
          onChange(d ? { id: d.id, name: d.name } : null);
        }}
      >
        <option value="">{none}</option>
        {value && !found && (
          <option value="missing" disabled>
            {value.name} (not connected)
          </option>
        )}
        {list
          .filter((g) => g.items.length)
          .map((g) => (
            <optgroup key={g.group} label={g.group}>
              {g.items.map((d) => (
                <option key={d.id} value={d.id}>
                  {d.name}
                </option>
              ))}
            </optgroup>
          ))}
      </select>
    </label>
  );
}

export function MicChoice({ devices }: { devices?: Devices }) {
  const { input } = useSettings().audio;
  const def = devices?.inputs.find((d) => d.is_default);
  return (
    <Choice
      label="Microphone"
      none={def ? `System default (${def.name})` : 'System default'}
      value={input}
      onChange={(v) => patch({ audio: { input: v } })}
      list={[
        { group: 'Microphones', items: devices?.inputs.filter((d) => !d.loopback) ?? [] },
        { group: 'Virtual and loopback', items: devices?.inputs.filter((d) => d.loopback) ?? [] },
      ]}
    />
  );
}

export function RouteChoice({ devices }: { devices?: Devices }) {
  const { route } = useSettings().audio;
  return (
    <Choice
      label="Route"
      none="None, others hear nothing from Voxform"
      value={route}
      onChange={(v) => patch({ audio: { route: v } })}
      list={[
        { group: 'Virtual cables', items: devices?.outputs.filter((d) => d.virtual_route) ?? [] },
        { group: 'Ordinary outputs, not usable as a microphone', items: devices?.outputs.filter((d) => !d.virtual_route) ?? [] },
      ]}
    />
  );
}

export function MonitorChoice({ devices }: { devices?: Devices }) {
  const { monitor_device } = useSettings().audio;
  return (
    <Choice
      label="Headphones"
      none="System default"
      value={monitor_device}
      onChange={(v) => patch({ audio: { monitor_device: v } })}
      list={[{ group: 'Outputs', items: devices?.outputs.filter((d) => !d.virtual_route) ?? [] }]}
    />
  );
}

/** What to do when no virtual cable exists. */
export function GetRoute({ devices, reload }: { devices?: Devices; reload: () => Promise<void> }) {
  const { platform } = useApp((a) => a.about);
  const { route } = useSettings().audio;
  const [busy, setBusy] = useState(false);
  const [later, setLater] = useState(false);
  const cables = devices?.outputs.filter((d) => d.virtual_route) ?? [];
  if (platform.can_manage) {
    const own = cables.find((d) => d.managed);
    const used = own && (route?.id === own.id || route?.name === own.name);
    const run = async (name: string) => {
      setBusy(true);
      await call(name);
      await reload();
      setBusy(false);
    };
    return (
      <div className="help">
        <p>
          {own
            ? 'Voxform’s own virtual microphone is ready. It disappears when you log out, or when you remove it here.'
            : 'On Linux, Voxform can create a virtual microphone in PulseAudio or PipeWire. It needs no driver and disappears when you log out.'}
        </p>
        <div className="inline">
          {!used && (
            <Button disabled={busy} icon="route" tone="primary" onClick={() => run('create_route')}>
              {own ? 'Use it' : 'Create virtual microphone'}
            </Button>
          )}
          {own && (
            <Button disabled={busy} icon="close" onClick={() => run('remove_route')}>
              Remove
            </Button>
          )}
        </div>
      </div>
    );
  }
  if (cables.length || !platform.providers.length) return null;
  const setup = platform.providers.find((p) => p.setup);
  const others = platform.providers.filter((p) => p !== setup);
  const start = async () => {
    setBusy(true);
    const ready = await call<boolean>('set_up_cable');
    await reload();
    setBusy(false);
    setLater(ready === false);
    if (ready) report('VB-CABLE is ready and selected as the route.', true);
  };
  return (
    <div className="help">
      <p>
        No virtual cable was found. Other applications can only record from a device, and only a driver can add one. Voxform does not include such a driver, but {setup ? `${setup.name} does the job` : 'one of these does the job'}.
      </p>
      {setup && (
        <>
          <Button tone="primary" icon="route" disabled={busy} onClick={start}>
            {busy ? 'Waiting for the setup…' : `Set up ${setup.name}`}
          </Button>
          {busy && <p role="status">Allow the setup when Windows asks, choose “Install Driver” in its window, and close it when it is done.</p>}
          {later && !busy && (
            <p role="status" className="note">
              The cable is not there yet. If the setup said it was successful, restart your computer and open Voxform again. If you closed it early, start it once more.
            </p>
          )}
          <p className="fine">
            Downloads 1.3 MB from vb-audio.com, checks that nobody changed it, and opens VB-Audio’s own setup. The driver is signed by Microsoft. VB-CABLE is a donationware, all participations are welcome:{' '}
            <button type="button" className="link" onClick={() => call('open_link', { url: setup.url })}>
              www.vb-cable.com
            </button>
          </p>
        </>
      )}
      <ul>
        {others.map((p) => (
          <li key={p.name}>
            <button type="button" className="link" onClick={() => call('open_link', { url: p.url })}>
              {p.name}
            </button>
            <small>
              {p.licence}. {p.note}
            </small>
          </li>
        ))}
      </ul>
      <Button icon="reset" disabled={busy} onClick={() => reload()}>
        Look again
      </Button>
    </div>
  );
}

/** One switch instead of choosing the cable in every single application. */
export function EverywhereSwitch() {
  const can = useApp((a) => a.about.platform.can_be_default);
  const snap = useApp((a) => a.snap);
  if (!can) return null;
  const { state } = snap.everywhere;
  return (
    <div className="verify">
      <Toggle
        label="Use Voxform in all applications"
        hint="While the voice changer is on, it is the default microphone of this computer. Your own microphone comes back when you turn it off or quit."
        value={snap.settings.everywhere}
        onChange={(everywhere) => patch({ everywhere })}
      />
      {snap.settings.everywhere && (
        <p role="status" className={cx(state === 'on' && 'good', (state === 'failed' || state === 'changed') && 'bad')}>
          {everywhereNote(snap)}
        </p>
      )}
      <p className="fine">An application in which you picked a certain microphone keeps it. Set it to “Default” once. Some only notice after a restart.</p>
    </div>
  );
}

export function Verify({ onDone }: { onDone?: (v: Verification) => void }) {
  const [v, setV] = useState<Verification>();
  const [busy, setBusy] = useState(false);
  const open = useApp((a) => a.snap.status.route.state === 'live');
  const all = useApp((a) => a.snap.everywhere.state === 'on');
  const run = async () => {
    setBusy(true);
    const r = await call<Verification>('verify_route');
    setBusy(false);
    setV(r);
    if (r) onDone?.(r);
  };
  return (
    <div className="verify">
      <Button icon="route" disabled={busy || !open} onClick={run}>
        {busy ? 'Listening at the far end…' : 'Test the route'}
      </Button>
      <p role="status" className={cx(v && (v.ok ? 'good' : 'bad'))}>
        {v
          ? v.message + (v.ok && v.capture && !all ? ` Choose “${v.capture}” as the microphone in your other application.` : '')
          : open
            ? 'Sends a short, quiet tone and listens for it on the other side of the cable.'
            : 'Turn Voxform on and choose a route first.'}
      </p>
    </div>
  );
}

export async function backup(kind: 'export_settings' | 'import_settings') {
  const r = await call<boolean | number | null>(kind);
  if (r === true) report('Backup saved.', true);
  if (typeof r === 'number') report(`Backup restored${r ? `, with ${r} of your presets` : ''}. The voice changer stays off until you turn it on.`, true);
}
