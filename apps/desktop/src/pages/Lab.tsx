import { Icon, Segmented, SpaceTrace, VoiceTrace } from '@voxform/ui';
import { useEffect, useReducer, useRef, useState, type Dispatch } from 'react';
import type { Go } from '../App';
import { call, patch, report, useApp, useCoalesced, useSettings } from '../api';
import { blank, cannotAdd, changed, editStage, initial, moveStage, reduce, startFrom, type LabAction, type LabState } from '../lab';
import { NORMAL, type Issue, type Param, type Preset, type Stage } from '../types';
import { Button, cx, db, Dialog, Empty, formatParam, IconButton, Slider } from '../ui';

const MAX_STAGES = 12;

/** Survives leaving the page, so a quick look at the library does not cost any work. */
let kept: LabState = initial(blank());

export function resetLab() {
  kept = initial(blank());
}

export function Lab({ sub }: { go: Go; sub?: string }) {
  const [s, send] = useReducer(reduce, kept);
  const stages = useApp((a) => a.about.stages);
  const cards = useApp((a) => a.cards);
  const { audio, active } = useSettings();
  const live = useApp((a) => a.snap.status.mic.state === 'live');
  const [at, setAt] = useState(0);
  const [json, setJson] = useState(false);
  const [asking, setAsking] = useState<string | null>(null);
  const [issues, setIssues] = useState<Issue[]>([]);
  const [info, setInfo] = useState<{ cpu: number; latency_ms: number; trace: number[]; space: boolean }>();
  const play = useCoalesced(async (p: Preset) => setIssues((await call<Issue[]>('draft', { preset: p })) ?? []));
  const starters = cards.filter((c) => c.kind !== 'timeline' && c.id !== NORMAL);
  const dirty = changed(s);
  const { doc } = s;
  /** Opening the page alone must not change how someone sounds in a running call. */
  const [opened, setOpened] = useState(false);
  const playing = useRef(false);
  playing.current ||= opened || dirty;

  const open = async (id: string) => {
    setAsking(null);
    setAt(0);
    setOpened(true);
    if (!id) return send({ type: 'open', doc: blank() });
    const p = await call<Preset>('preset', { id });
    if (p) send({ type: 'open', doc: startFrom(p) });
  };
  const request = (id: string) => (dirty ? setAsking(id) : void open(id));

  const asked = useRef(false);
  useEffect(() => {
    if (asked.current) return;
    asked.current = true;
    if (sub && doc.id !== sub) request(sub);
    else if (!sub && !dirty && !doc.id.startsWith('user.') && starters.some((c) => c.id === active.voice)) {
      void call<Preset>('preset', { id: active.voice }).then((p) => p && send({ type: 'open', doc: startFrom(p) }));
    }
  }, []);

  // Every change is audible at once; leaving the page brings the selected voice back.
  useEffect(() => {
    kept = s;
    if (playing.current) void play(doc);
    const t = setTimeout(async () => {
      const [cost, trace] = await Promise.all([call<{ cpu: number; latency_ms: number }>('measure', { preset: doc }), call<number[]>('trace', { preset: doc })]);
      if (cost && trace) setInfo({ ...cost, trace, space: doc.kind === 'soundspace' });
    }, 450);
    return () => clearTimeout(t);
  }, [doc, opened]);
  useEffect(() => () => void call('draft', { preset: null }), []);

  const save = async () => {
    const id = await call<string>('save_preset', { preset: doc, select: true });
    if (!id) return;
    if (doc.kind === 'soundspace') await patch({ active: { space: id } });
    send({ type: 'saved', id });
    report(`${doc.name} is saved. You find it under ${doc.kind === 'soundspace' ? 'Soundspace' : 'Voices, Yours'}.`, true);
  };

  const index = Math.min(at, doc.chain.length - 1);
  const spec = stages.find((x) => x.id === doc.chain[index]?.stage);

  return (
    <div className="page lab" onKeyDown={(e) => {
      if (!(e.ctrlKey || e.metaKey) || e.target instanceof HTMLTextAreaElement) return;
      const k = e.key.toLowerCase();
      const what = k === 'z' ? (e.shiftKey ? 'redo' : 'undo') : k === 'y' ? 'redo' : null;
      if (what) {
        e.preventDefault();
        send({ type: what });
      }
    }}>
      <header className="bar">
        <h1 className="sr">Voice Lab</h1>
        <input
          className="title"
          aria-label="Name"
          maxLength={32}
          value={doc.name}
          onChange={(e) => send({ type: 'edit', doc: { ...doc, name: e.target.value }, group: 'name' })}
          onBlur={() => send({ type: 'settle' })}
        />
        <div className="inline">
          <IconButton icon="undo" label="Undo" disabled={!s.past.length} onClick={() => send({ type: 'undo' })} />
          <IconButton icon="redo" label="Redo" disabled={!s.future.length} onClick={() => send({ type: 'redo' })} />
          <IconButton icon="code" label="Show as JSON" pressed={json} onClick={() => setJson(!json)} />
          <IconButton icon="bypass" label="Bypass, to compare" pressed={audio.bypass} onClick={() => patch({ audio: { bypass: !audio.bypass } })} />
          <Button icon="import" onClick={async () => {
            const id = await call<string | null>('import_preset');
            if (id) request(id);
          }}>
            Import
          </Button>
          <Button tone="primary" icon="check" disabled={!doc.name.trim() || issues.length > 0 || (!dirty && doc.id.startsWith('user.'))} onClick={save}>
            Save
          </Button>
        </div>
      </header>

      <div className="lab-meta">
        <label className="pick">
          Start from
          <select value="" onChange={(e) => request(e.target.value === '-' ? '' : e.target.value)}>
            <option value="" disabled>
              Choose…
            </option>
            <option value="-">An empty chain</option>
            <optgroup label="Voices">
              {starters.filter((c) => c.kind === 'voice').map((c) => (
                <option key={c.id} value={c.id}>{c.name}</option>
              ))}
            </optgroup>
            <optgroup label="Soundspaces">
              {starters.filter((c) => c.kind === 'soundspace').map((c) => (
                <option key={c.id} value={c.id}>{c.name}</option>
              ))}
            </optgroup>
          </select>
        </label>
        <Segmented
          label="Save as"
          value={doc.kind === 'soundspace' ? 'soundspace' : 'voice'}
          onChange={(kind) => send({ type: 'edit', doc: { ...doc, kind } })}
          options={[{ value: 'voice', label: 'Voice' }, { value: 'soundspace', label: 'Soundspace' }]}
        />
        {info && (
          <div className="cost" title="Measured on this computer with one second of test signal">
            {info.space === (info.trace.length > 96) && (info.space ? <SpaceTrace points={info.trace} width={120} height={28} /> : <VoiceTrace points={info.trace} width={120} height={28} className={cx(live && !audio.bypass && 'live')} />)}
            <span>
              <b>{(info.cpu * 100).toFixed(1)} %</b> of one core
            </span>
            <span>
              <b>{info.latency_ms.toFixed(1)} ms</b> delay
            </span>
          </div>
        )}
      </div>

      {json ? (
        <Json doc={doc} issues={issues} send={send} />
      ) : (
        <div className="bench">
          <Chain doc={doc} stages={stages} at={index} setAt={setAt} send={send} />
          {spec ? <Params key={`${index}${spec.id}`} doc={doc} at={index} spec={spec} send={send} /> : <Empty>The chain is empty, so your own voice passes through. Add a first stage on the left.</Empty>}
        </div>
      )}

      <Dialog
        title="Discard your changes?"
        open={asking !== null}
        onClose={() => setAsking(null)}
        actions={
          <>
            <Button onClick={() => setAsking(null)}>Keep editing</Button>
            <Button tone="danger" onClick={() => open(asking ?? '')}>Discard</Button>
          </>
        }
      >
        <p>{doc.name} has changes that are not saved.{active.voice === doc.id && ' The saved version stays as it is.'}</p>
      </Dialog>
    </div>
  );
}

function Chain({ doc, stages, at, setAt, send }: { doc: Preset; stages: Stage[]; at: number; setAt: (i: number) => void; send: Dispatch<LabAction> }) {
  const [adding, setAdding] = useState(false);
  const [drag, setDrag] = useState<number | null>(null);
  const [over, setOver] = useState<number | null>(null);
  const list = useRef<HTMLOListElement>(null);
  const move = (from: number, to: number) => {
    const next = moveStage(doc, from, to);
    if (next === doc) return;
    send({ type: 'edit', doc: next });
    setAt(to);
  };
  const slot = (y: number) => {
    const rows = [...list.current!.children].map((r) => r.getBoundingClientRect());
    const i = rows.findIndex((r) => y < r.bottom);
    return i < 0 ? rows.length - 1 : i;
  };
  return (
    <section className="chain" aria-label="Chain">
      <p className="end">Microphone</p>
      <ol ref={list}>
        {doc.chain.map((c, i) => {
          const spec = stages.find((x) => x.id === c.stage);
          const name = spec?.label ?? c.stage;
          return (
            <li key={i} className={cx(i === at && 'on', !c.enabled && 'skipped', drag === i && 'dragging', over === i && drag !== null && drag !== i && (drag < i ? 'after' : 'before'))}>
              <span
                className="grip"
                aria-hidden="true"
                onPointerDown={(e) => {
                  e.currentTarget.setPointerCapture(e.pointerId);
                  setDrag(i);
                }}
                onPointerMove={(e) => drag !== null && setOver(slot(e.clientY))}
                onPointerUp={() => {
                  if (drag !== null && over !== null) move(drag, over);
                  setDrag(null);
                  setOver(null);
                }}
                onPointerCancel={() => (setDrag(null), setOver(null))}
              >
                <Icon name="grip" size={16} />
              </span>
              <button
                type="button"
                className="stage"
                aria-current={i === at}
                aria-description="Alt and the arrow keys move this stage"
                onClick={() => setAt(i)}
                onKeyDown={(e) => {
                  const d = e.altKey ? { ArrowUp: -1, ArrowDown: 1 }[e.key] : undefined;
                  if (d) {
                    e.preventDefault();
                    move(i, i + d);
                  }
                }}
              >
                {name}
              </button>
              <button
                type="button"
                role="switch"
                className="switch small"
                aria-checked={c.enabled}
                aria-label={`${name} on`}
                onClick={() => send({ type: 'edit', doc: editStage(doc, i, { enabled: !c.enabled }) })}
              >
                <span />
              </button>
              <IconButton icon="close" size={14} label={`Remove ${name}`} onClick={() => send({ type: 'edit', doc: { ...doc, chain: doc.chain.filter((_, k) => k !== i) } })} />
            </li>
          );
        })}
      </ol>
      <div className="add">
        <Button icon={adding ? 'minus' : 'plus'} aria-expanded={adding} onClick={() => setAdding(!adding)}>
          {adding ? 'Close' : 'Add stage'}
        </Button>
        {adding && (
          <ul>
            {stages.map((x) => {
              const no = cannotAdd(doc, x.id, MAX_STAGES);
              return (
                <li key={x.id}>
                  <button
                    type="button"
                    disabled={!!no}
                    title={no ?? undefined}
                    onClick={() => {
                      const to = doc.chain.length ? at + 1 : 0;
                      const chain = [...doc.chain];
                      chain.splice(to, 0, { stage: x.id, enabled: true, params: {} });
                      send({ type: 'edit', doc: { ...doc, chain } });
                      setAt(to);
                      setAdding(false);
                    }}
                  >
                    <b>{x.label}</b>
                    <small>{no ?? x.summary}</small>
                  </button>
                </li>
              );
            })}
          </ul>
        )}
      </div>
      <p className="end">Route</p>
    </section>
  );
}

function Params({ doc, at, spec, send }: { doc: Preset; at: number; spec: Stage; send: Dispatch<LabAction> }) {
  const stage = doc.chain[at];
  const put = (p: Param, v: number | string) =>
    send({ type: 'edit', doc: editStage(doc, at, { params: { ...stage.params, [p.id]: v } }), group: `${at}.${p.id}` });
  return (
    <section className="params" aria-label={`${spec.label} settings`} onPointerUp={() => send({ type: 'settle' })} onBlur={() => send({ type: 'settle' })}>
      <header>
        <div>
          <h2>{spec.label}</h2>
          <p>{spec.summary}</p>
        </div>
        <Button icon="reset" disabled={!Object.keys(stage.params).length} onClick={() => send({ type: 'edit', doc: editStage(doc, at, { params: {} }) })}>
          Reset stage
        </Button>
      </header>
      <div className="grid">
        {spec.params.map((p) => {
          const c = p.curve;
          if (c.type === 'choice') {
            const v = String(stage.params[p.id] ?? c.options[p.default]);
            return (
              <div className="slider" key={p.id}>
                <div className="slider-head">
                  <span>{p.label}</span>
                </div>
                <Segmented label={p.label} value={v} onChange={(o) => put(p, o)} options={c.options.map((o) => ({ value: o, label: o.charAt(0).toUpperCase() + o.slice(1) }))} />
                <small>{p.help}</small>
              </div>
            );
          }
          return (
            <Slider
              key={p.id}
              label={p.label}
              value={Number(stage.params[p.id] ?? p.default)}
              min={p.min}
              max={p.max}
              reset={p.default}
              log={c.type === 'log'}
              format={(v) => formatParam(p, v)}
              hint={p.help}
              onChange={(v) => put(p, Number(v.toPrecision(4)))}
            />
          );
        })}
      </div>
      <footer>
        <Slider label="Voice level" value={doc.gain_db} min={-24} max={12} reset={0} format={db} hint="Balances this voice against the others. A limiter always follows." onChange={(v) => send({ type: 'edit', doc: { ...doc, gain_db: Number(v.toFixed(1)) }, group: 'gain' })} />
        <label className="field">
          Description
          <input maxLength={200} value={doc.description} placeholder="What does it sound like?" onChange={(e) => send({ type: 'edit', doc: { ...doc, description: e.target.value }, group: 'description' })} />
        </label>
      </footer>
    </section>
  );
}

function Json({ doc, issues, send }: { doc: Preset; issues: Issue[]; send: Dispatch<LabAction> }) {
  const [text, setText] = useState(() => JSON.stringify(doc, null, 2));
  const [error, setError] = useState<string | null>(null);
  const own = useRef(doc);
  // Undo and redo change the document from outside.
  useEffect(() => {
    if (own.current !== doc) setText(JSON.stringify(doc, null, 2));
    own.current = doc;
  }, [doc]);
  const edit = (t: string) => {
    setText(t);
    try {
      const v = JSON.parse(t) as Preset;
      if (!v || typeof v !== 'object' || !Array.isArray(v.chain)) throw new Error('A preset needs a "chain" list.');
      const next = { ...blank(), ...v, id: doc.id, chain: v.chain.map((c) => ({ ...c, enabled: c.enabled !== false, params: c.params ?? {} })) };
      own.current = next;
      setError(null);
      send({ type: 'edit', doc: next, group: 'json' });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  return (
    <section className="json">
      <textarea aria-label="Preset as JSON" spellCheck={false} value={text} onChange={(e) => edit(e.target.value)} onBlur={() => send({ type: 'settle' })} />
      <div role="status">
        {error ? <p className="bad">{error}</p> : issues.length ? issues.map((i) => <p key={i.at + i.message} className="bad"><code>{i.at}</code> {i.message}</p>) : <p>Valid. This is exactly what Export writes to a file.</p>}
      </div>
    </section>
  );
}
