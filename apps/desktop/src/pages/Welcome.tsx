import { Wordmark, VoiceTrace } from '@voxform/ui';
import { useState } from 'react';
import { Messages } from '../App';
import { patch, useApp, useMeterValue, useSettings } from '../api';
import { EverywhereSwitch, GetRoute, MicChoice, RouteChoice, useDevices, Verify } from '../devices';
import { Meter } from '../Strip';
import { Button, cx, Toggle } from '../ui';
import { togglePin } from './Voices';

const STEPS = ['Microphone', 'Route', 'Test', 'Favourites'] as const;

/** First start. Every step can be skipped, and nothing opens the microphone before the user does. */
export function Welcome() {
  const [step, setStep] = useState(0);
  const s = useSettings();
  const status = useApp((a) => a.snap.status);
  const [devices, reload] = useDevices();
  const [ok, setOk] = useState(false);
  const heard = useMeterValue((m) => m.mic > 0.02, false);
  const [everHeard, setEver] = useState(false);
  if (heard && !everHeard) setEver(true);
  const route = devices?.outputs.find((d) => d.id === s.audio.route?.id || d.name === s.audio.route?.name);
  const done = () => patch({ onboarded: true });
  const next = () => (step === STEPS.length - 1 ? done() : setStep(step + 1));
  const ready = [status.mic.state === 'live' && everHeard, status.route.state === 'live' && !!route?.virtual_route, ok, true][step];

  return (
    <div className="welcome">
      <header>
        <Wordmark height={26} />
        <ol aria-label="Setup steps">
          {STEPS.map((n, i) => (
            <li key={n} aria-current={i === step ? 'step' : undefined} className={cx(i < step && 'past')}>
              {n}
            </li>
          ))}
        </ol>
      </header>
      <main>
        {step === 0 && (
          <>
            <h1>Let’s hear your microphone</h1>
            <p>Voxform changes your voice on this computer. Audio is processed in memory, never recorded and never sent anywhere.</p>
            <MicChoice devices={devices} />
            {s.audio.running ? (
              <div className="listen">
                <Meter of="mic" className="tall" />
                <p role="status">{status.mic.state !== 'live' ? 'Opening the microphone…' : everHeard ? 'That works. Voxform hears you.' : 'Say something. The bar should move.'}</p>
              </div>
            ) : (
              <Button tone="primary" icon="mic" onClick={() => patch({ audio: { running: true } })}>
                Turn on the microphone
              </Button>
            )}
          </>
        )}
        {step === 1 && (
          <>
            <h1>Where should your voice go?</h1>
            <p>Voxform plays the changed voice into a virtual cable. Your game, call or stream then uses the other end of that cable as its microphone.</p>
            <GetRoute devices={devices} reload={reload} />
            <RouteChoice devices={devices} />
            {route?.virtual_route && <EverywhereSwitch />}
            {route && !route.virtual_route && <p className="note">This is an ordinary output. People near you would hear it, but no application can use it as a microphone.</p>}
          </>
        )}
        {step === 2 && (
          <>
            <h1>Check the connection</h1>
            <p>Voxform sends a short tone through the cable and listens on the other side.</p>
            <Verify onDone={(v) => setOk(v.ok)} />
            {route?.capture && (
              <div className="help">
                <p>
                  {s.everywhere ? (
                    <>Discord, OBS, your browser and your games use Voxform by themselves as long as their input device is “Default”. Otherwise choose </>
                  ) : (
                    <>In Discord, OBS, your browser or your game, open the voice settings and choose </>
                  )}
                  <b>{route.capture}</b> as the input device. Turn off that application’s own noise suppression if a voice sounds chopped.
                </p>
              </div>
            )}
          </>
        )}
        {step === 3 && <Favourites />}
      </main>
      <Messages />
      <footer>
        {step > 0 && <Button onClick={() => setStep(step - 1)}>Back</Button>}
        <span />
        {!ready && (
          <button type="button" className="link" onClick={next}>
            {step === 2 ? 'Skip the test' : 'Skip this step'}
          </button>
        )}
        <Button tone="primary" disabled={!ready} onClick={next}>
          {step === STEPS.length - 1 ? 'Start using Voxform' : 'Continue'}
        </Button>
      </footer>
    </div>
  );
}

function Favourites() {
  const s = useSettings();
  const cards = useApp((a) => a.cards).filter((c) => c.kind === 'voice' && c.category !== 'utility' && c.origin === 'bundled');
  return (
    <>
      <h1>Pick a few favourites</h1>
      <p>Optional. Pinned voices get the shortcuts Ctrl+Shift+F1 to F5 and a place in the overlay. You can change them at any time.</p>
      <div className="faves">
        {cards.map((c) => (
          <button key={c.id} type="button" aria-pressed={s.pins.includes(c.id)} title={c.description} onClick={() => togglePin(s, c.id)}>
            <VoiceTrace points={c.trace} width={90} height={24} />
            {c.name}
          </button>
        ))}
      </div>
      <Toggle label="Show the overlay above other windows" hint="A small bar with your pinned voices. Ctrl+Shift+F11 hides it." value={s.overlay.enabled} onChange={(enabled) => patch({ overlay: { enabled, visible: true } })} />
    </>
  );
}
