import { Mark, Segmented } from '@voxform/ui';
import { useEffect, useRef, useState } from 'react';
import type { Go } from '../App';
import { call, patch, report, setNews, useApp, useLive, useMeters, useMeterValue, useSettings } from '../api';
import { backup, EverywhereSwitch, GetRoute, MicChoice, MonitorChoice, RouteChoice, useDevices, Verify } from '../devices';
import { Shortcut } from '../Shortcut';
import type { About, Meters, News, Snapshot, Unit } from '../types';
import { Button, db, Dialog, percent, Row, Slider, Toggle } from '../ui';

const SECTIONS = { audio: 'Audio', overlay: 'Overlay', shortcuts: 'Shortcuts', look: 'Appearance', packs: 'Packs and updates', data: 'Start and data', about: 'About' };
type Section = keyof typeof SECTIONS;

export function SettingsPage({ sub }: { go: Go; sub?: string }) {
  const [at, setAt] = useState<Section>(sub && sub in SECTIONS ? (sub as Section) : 'audio');
  useEffect(() => {
    if (sub && sub in SECTIONS) setAt(sub as Section);
  }, [sub]);
  const Body = { audio: Audio, overlay: OverlaySettings, shortcuts: Shortcuts, look: Look, packs: Packs, data: Data, about: AboutPage }[at];
  return (
    <div className="page settings">
      <header className="bar">
        <h1>Settings</h1>
      </header>
      <div className="tabs" role="group" aria-label="Section">
        {(Object.keys(SECTIONS) as Section[]).map((k) => (
          <button key={k} type="button" aria-pressed={k === at} onClick={() => setAt(k)}>
            {SECTIONS[k]}
          </button>
        ))}
      </div>
      <Body />
    </div>
  );
}

function Audio() {
  const { audio } = useSettings();
  const [devices, reload] = useDevices();
  const [trim, setTrim] = useLive(audio.trim_db, (v) => patch({ audio: { trim_db: v } }));
  const [out, setOut] = useLive(audio.output_db, (v) => patch({ audio: { output_db: v } }));
  const [mon, setMon] = useLive(audio.monitor_level, (v) => patch({ audio: { monitor_level: v } }));
  return (
    <div className="columns">
      <section>
        <h2>Input</h2>
        <MicChoice devices={devices} />
        <Row label="Channel" hint="For interfaces with a microphone on one side only.">
          <Segmented
            label="Channel"
            value={audio.input_channel}
            onChange={(v) => patch({ audio: { input_channel: v } })}
            options={[{ value: 'mix', label: 'Both' }, { value: 'left', label: 'Left' }, { value: 'right', label: 'Right' }]}
          />
        </Row>
        <Slider label="Microphone gain" value={trim} min={-24} max={24} reset={0} format={db} onChange={setTrim} />
        <h2>Hear yourself</h2>
        <Toggle label="Play the result in my headphones" hint="With speakers your microphone would pick it up again." value={audio.monitor} onChange={(monitor) => patch({ audio: { monitor } })} />
        <MonitorChoice devices={devices} />
        <Slider label="Headphone volume" value={mon} min={0} max={1} reset={0.7} format={percent} onChange={setMon} />
      </section>
      <section>
        <h2>Route to other applications</h2>
        <RouteChoice devices={devices} />
        <GetRoute devices={devices} reload={reload} />
        <EverywhereSwitch />
        <Verify />
        <Slider label="Output level" value={out} min={-24} max={12} reset={0} format={db} hint="A limiter behind this control prevents distortion." onChange={setOut} />
        <h2>Delay</h2>
        <Row label="Buffering" hint={{ low: 'Shortest delay. May crackle on a busy computer.', balanced: 'Recommended.', safe: 'For slow computers or wireless headsets.' }[audio.latency]}>
          <Segmented
            label="Buffering"
            value={audio.latency}
            onChange={(v) => patch({ audio: { latency: v } })}
            options={[{ value: 'low', label: 'Low' }, { value: 'balanced', label: 'Balanced' }, { value: 'safe', label: 'Safe' }]}
          />
        </Row>
        <Readings />
      </section>
    </div>
  );
}

function Readings() {
  const live = useApp((a) => a.snap.status.mic.state === 'live');
  const v = useMeterValue((m) => {
    const l = m.latency;
    return [l.total, l.capture, l.buffer, l.processing, l.playback, m.load * 100].map((n) => Math.round(n)).join() + `,${m.gaps}`;
  }, '').split(',');
  if (!live || !v[1]) return null;
  return (
    <dl className="readout">
      {['Total delay', 'Capture', 'Clock buffer', 'Voice and space', 'Playback', 'Audio thread', 'Interruptions'].map((n, i) => (
        <div key={n}>
          <dt>{n}</dt>
          <dd>{v[i]}{i < 5 ? ' ms' : i === 5 ? ' %' : ''}</dd>
        </div>
      ))}
      <p className="fine">Estimated from what the devices report. Drivers may add more.</p>
    </dl>
  );
}

function OverlaySettings() {
  const { overlay, hotkeys } = useSettings();
  const [opacity, setOpacity] = useLive(overlay.opacity, (v) => patch({ overlay: { opacity: v } }));
  const key = hotkeys.enabled ? hotkeys.map.overlay_click : undefined;
  return (
    <div className="narrow">
      <p>A small bar above your other windows, for changing voices without leaving what you are doing.</p>
      <Toggle label="Use the overlay" hint="When this is off, no overlay window exists." value={overlay.enabled} onChange={(enabled) => patch({ overlay: { enabled, visible: true } })} />
      <Toggle label="Visible now" value={overlay.visible} disabled={!overlay.enabled} onChange={(visible) => patch({ overlay: { visible } })} />
      <Toggle
        label="Click through"
        hint={key ? `The mouse reaches the window behind it. ${key} makes the overlay clickable again.` : 'Set a shortcut for “Overlay click-through” first, or you can only undo this here.'}
        value={overlay.click_through}
        disabled={!overlay.enabled}
        onChange={(click_through) => patch({ overlay: { click_through } })}
      />
      <Row label="Size">
        <Segmented label="Size" value={overlay.size} onChange={(size) => patch({ overlay: { size } })} options={[{ value: 'small', label: 'Small' }, { value: 'medium', label: 'Medium' }, { value: 'large', label: 'Large' }]} />
      </Row>
      <Slider label="Opacity" value={opacity} min={0.35} max={1} reset={0.95} format={percent} onChange={setOpacity} />
      <Row label="Position" hint="Drag the overlay by its handle to move it.">
        <Button disabled={!overlay.position} onClick={() => patch({ overlay: { position: null } })}>Back to top centre</Button>
      </Row>
      <p className="fine">
        The overlay is an ordinary window. It appears above games that run windowed or borderless. Exclusive fullscreen games draw over every other window, and Voxform does not try to work around that. It never touches the
        game itself.
      </p>
    </div>
  );
}

function Shortcuts() {
  const { hotkeys } = useSettings();
  const actions = useApp((a) => a.about.actions);
  return (
    <div className="narrow">
      <Toggle label="Global shortcuts" hint="They work while other windows are in front. Other keys are never read." value={hotkeys.enabled} onChange={(enabled) => patch({ hotkeys: { enabled } })} />
      <ul className="keys-list">
        {actions.map(([id, label]) => (
          <li key={id} className="row">
            <span>{label}</span>
            <Shortcut action={id} label={label} />
          </li>
        ))}
      </ul>
      <Button icon="reset" onClick={() => call('reset_shortcuts')}>Restore defaults</Button>
      <p className="fine">Pinned voices follow the order in which you pinned them. The system or another application may already own a combination; Voxform tells you here if one could not be registered.</p>
    </div>
  );
}

function Look() {
  const { look } = useSettings();
  return (
    <div className="narrow">
      <Row label="Motion" hint={look.motion === 'system' ? 'Follows your system setting.' : undefined}>
        <Segmented label="Motion" value={look.motion} onChange={(motion) => patch({ look: { motion } })} options={[{ value: 'system', label: 'System' }, { value: 'reduced', label: 'Reduced' }, { value: 'full', label: 'Full' }]} />
      </Row>
      <Toggle label="High contrast" value={look.high_contrast} onChange={(high_contrast) => patch({ look: { high_contrast } })} />
      <Toggle label="Quiet visuals" hint="Slower meters and less work for the graphics card." value={look.quiet} onChange={(quiet) => patch({ look: { quiet } })} />
    </div>
  );
}

function Packs() {
  const { updates } = useSettings();
  const news = useApp((a) => a.news);
  const about = useApp((a) => a.about);
  const [busy, setBusy] = useState('');
  const check = async () => {
    setBusy('check');
    const n = await call<News>('check_packs');
    if (n) setNews(n);
    setBusy('');
  };
  const install = async (id: string, title: string) => {
    setBusy(id);
    const n = await call<number>('install_pack', { id });
    if (n) {
      report(`${title}: ${n} presets installed.`, true);
      const fresh = await call<News>('news');
      if (fresh) setNews(fresh);
    }
    setBusy('');
  };
  const channel = async (c: 'stable' | 'preview') => {
    await patch({ updates: { channel: c } });
    const n = await call<News>('news');
    if (n) setNews(n);
  };
  const packs = news?.index.packs ?? [];
  return (
    <div className="columns">
      <section>
        <h2>Voice packs</h2>
        <p>Reviewed voices and soundspaces from the Voxform project. Packs contain settings only, never programs.</p>
        <div className="inline">
          <Button icon="reset" disabled={!!busy} onClick={check}>{busy === 'check' ? 'Checking…' : 'Check now'}</Button>
          <Button icon="import" onClick={async () => {
            const n = await call<number | null>('import_pack');
            if (n !== null && n !== undefined) report(n ? `${n} community presets added.` : 'Everything in this pack is already installed.', !!n);
          }}>
            Import a pack file
          </Button>
        </div>
        {updates.last_check && <p className="fine">Last checked {new Date(updates.last_check * 1000).toLocaleString()}.</p>}
        <ul className="packs">
          {packs.map((p) => (
            <li key={p.id}>
              <div>
                <h3>{p.title}</h3>
                <small>
                  {p.published}, {Math.ceil(p.bytes / 1024)} KB
                </small>
              </div>
              {news!.installed.includes(p.id) ? <small className="good">Installed</small> : <Button tone="primary" disabled={!!busy} onClick={() => install(p.id, p.title)}>{busy === p.id ? 'Installing…' : 'Install'}</Button>}
              {p.notes && <p>{p.notes}</p>}
              <ul>
                {p.presets.map((x) => (
                  <li key={x.id}>
                    <b>{x.name}</b> {x.description}
                  </li>
                ))}
              </ul>
            </li>
          ))}
        </ul>
        {updates.last_check && !packs.length && <p>No packs are published at the moment.</p>}
      </section>
      <section>
        <h2>Updates</h2>
        <Toggle label="Check once a day" hint="Off by default. Reads one public file from GitHub; GitHub sees your IP address like on any visit." value={updates.automatic} onChange={(automatic) => patch({ updates: { automatic } })} />
        <Row label="Application releases" hint="Preview versions arrive earlier and are less tested.">
          <Segmented label="Release channel" value={updates.channel} onChange={channel} options={[{ value: 'stable', label: 'Stable' }, { value: 'preview', label: 'Preview' }]} />
        </Row>
        <p>
          You are using version {about.version}.{' '}
          {news?.app_update ? (
            <>
              Version {news.app_update.version} is available. <button type="button" className="link" onClick={() => call('open_link', { url: news.app_update!.url })}>Open the release page</button>
            </>
          ) : (
            updates.last_check && 'No newer version is listed.'
          )}
        </p>
        <p className="fine">Voxform never installs a new version by itself.</p>
        <p className="fine">Packs come only from {about.pack_source} and are checked against their published SHA-256 sums.</p>
      </section>
    </div>
  );
}

function Data() {
  const { startup } = useSettings();
  const [asking, setAsking] = useState(false);
  const presets = useRef<HTMLInputElement>(null);
  const sounds = useRef<HTMLInputElement>(null);
  return (
    <div className="columns">
      <section>
        <h2>Start</h2>
        <Toggle label="Start with the system" value={startup.with_system} onChange={(with_system) => patch({ startup: { with_system } })} />
        <Toggle label="Start in the tray" value={startup.hidden} onChange={(hidden) => patch({ startup: { hidden } })} />
        <Toggle label="Closing the window keeps Voxform running" hint="Quit from the tray icon." value={startup.close_to_tray} onChange={(close_to_tray) => patch({ startup: { close_to_tray } })} />
        <Toggle label="Resume the voice changer at start" hint="If it was on when Voxform was closed." value={startup.resume_audio} onChange={(resume_audio) => patch({ startup: { resume_audio } })} />
        <Row label="Setup" hint="Microphone, route and test, step by step.">
          <Button onClick={() => patch({ onboarded: false })}>Run again</Button>
        </Row>
      </section>
      <section>
        <h2>Your data</h2>
        <p>Microphone audio is processed in memory and discarded at once. It is never saved or sent anywhere. Settings, presets and sounds stay in one folder on this computer.</p>
        <div className="stack">
          <Button icon="folder" onClick={() => call('open_data_folder')}>Open the folder</Button>
          <Button icon="export" onClick={() => backup('export_settings')}>Back up settings and presets</Button>
          <Button icon="import" onClick={() => backup('import_settings')}>Restore a backup</Button>
          <Button icon="reset" tone="danger" onClick={() => setAsking(true)}>Reset Voxform</Button>
        </div>
      </section>
      <Dialog
        title="Reset Voxform?"
        open={asking}
        onClose={() => setAsking(false)}
        actions={
          <>
            <Button onClick={() => setAsking(false)}>Cancel</Button>
            <Button tone="danger" onClick={() => call('factory_reset', { presets: presets.current!.checked, sounds: sounds.current!.checked }).then(() => setAsking(false))}>Reset</Button>
          </>
        }
      >
        <p>All settings return to their defaults and the voice changer turns off. Virtual cables and other software are not touched.</p>
        <label className="check"><input ref={presets} type="checkbox" /> Also delete my own presets</label>
        <label className="check"><input ref={sounds} type="checkbox" /> Also delete my soundboard</label>
      </Dialog>
    </div>
  );
}

/** What helps with a report about sound: devices, settings and measurements. No paths, no audio. */
function diagnostics(about: About, { settings: s, status }: Snapshot, m: Meters | null): string {
  const unit = (name: string, u: Unit) => `${name}: ${u.state}${u.device ? `, ${u.device}` : ''}${u.rate ? `, ${u.rate} Hz` : ''}${u.reason ? `, ${u.reason}` : ''}${u.detail ? ` (${u.detail})` : ''}`;
  return [
    `Voxform ${about.version}, ${about.platform.os}`,
    unit('Microphone', status.mic),
    unit('Route', status.route),
    unit('Headphones', status.monitor),
    `Buffering: ${s.audio.latency}`,
    `Voice: ${s.active.voice}, soundspace: ${s.active.space ?? 'none'}`,
    m && status.running ? `Delay: ${m.latency.total.toFixed(1)} ms, load: ${percent(m.load)}, interruptions: ${m.gaps}` : 'Voice changer is off',
    `Reconnections: ${status.recoveries}${status.fault ? ', voice stopped after a fault' : ''}`,
  ].join('\n');
}

function AboutPage() {
  const about = useApp((a) => a.about);
  const snap = useApp((a) => a.snap);
  const meters = useRef<Meters | null>(null);
  useMeters((m) => (meters.current = m));
  const [copied, setCopied] = useState(false);
  const repo = 'https://github.com/V-Vendetta21/Voxform';
  const link = (label: string, path = '') => <button type="button" className="link" onClick={() => call('open_link', { url: repo + path })}>{label}</button>;
  return (
    <div className="narrow about">
      <Mark size={56} />
      <h2>Voxform {about.version}</h2>
      <p>A free, open-source voice changer that runs on your own computer. MIT licence. No account, no cloud, no telemetry.</p>
      {about.platform.support !== 'primary' && <p className="note">{about.platform.os === 'linux' ? 'Linux support is experimental. Windows is the main target.' : 'This platform has not been tested by the project.'}</p>}
      <p className="inline">
        {link('Source code')} {link('Report a problem', '/issues')} {link('Write your own voice', '/blob/main/docs/presets.md')} {link('Licences of included work', '/blob/main/THIRD_PARTY_NOTICES.md')}
      </p>
      <p className="inline">
        <Button onClick={() => navigator.clipboard.writeText(diagnostics(about, snap, meters.current)).then(() => setCopied(true), report)}>Copy diagnostics</Button>
        <span role="status" className="fine">{copied ? 'Copied. Read it before you share it: it names your audio devices.' : 'Device names, sample rates and measurements for a problem report. Never audio.'}</span>
      </p>
      <p className="fine">Voices are effects. They do not imitate real people. Tell others when it matters that they are not hearing your natural voice.</p>
    </div>
  );
}
