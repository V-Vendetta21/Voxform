import { Icon } from '@voxform/ui';
import { useState } from 'react';
import { nameOf, timeline, voices } from './library';
import { clearError, setAge, setBypass, setVoice, start, stop, useDemo } from './player';
import { Button } from './ui';
import { Wave } from './Wave';

const PICKS = ['core.android', 'core.deep', 'core.tiny', 'core.gravel', 'core.hologram', 'core.abyss'];

export function Hero() {
  const demo = useDemo();
  const on = demo.state !== 'off';
  return (
    <section className="hero" id="top">
      <div className="wrap hero-text">
        <h1>Change your voice while you speak.</h1>
        <div>
          <p>Voxform is a voice changer for games, calls and streams. It runs on your own computer, so there is no account, no cloud and no recording.</p>
          <p className="promise">Free. Open source. Real-time.</p>
          <div className="row">
            <a className="btn primary" href="#download">
              Get Voxform
            </a>
            <Button icon={on ? 'stop' : 'play'} onClick={() => (on ? stop() : start('clip'))}>
              {on ? 'Stop' : 'Hear it change'}
            </Button>
          </div>
        </div>
      </div>
      <Wave />
      <div className="wrap hero-foot">
        <div className="picks" role="group" aria-label="Voice on the right side">
          {PICKS.map((id) => (
            <button key={id} type="button" aria-pressed={demo.voice === id && !demo.bypass} onClick={() => setVoice(id)}>
              {voices.find((v) => v.id === id)!.name}
            </button>
          ))}
          <button type="button" aria-pressed={demo.voice === timeline.id && !demo.bypass} onClick={() => setAge(demo.age)}>
            Timeline
          </button>
        </div>
        <p className="fine">
          {demo.state === 'on'
            ? 'The height is the loudness you hear, before and after the engine. The shape inside is a spoken “ah”.'
            : `Left, a spoken “ah”. Right, the same sound as ${nameOf(demo.voice, demo.age)}, drawn from what the Voxform engine really puts out.`}{' '}
          Drag the crossing to compare.
        </p>
        <Microphone />
        {demo.error && (
          <p className="error" role="alert">
            <Icon name="alert" size={18} /> {demo.error}
            <button type="button" onClick={clearError} aria-label="Dismiss">
              <Icon name="close" size={16} />
            </button>
          </p>
        )}
      </div>
    </section>
  );
}

function Microphone() {
  const demo = useDemo();
  const [asked, setAsked] = useState(false);
  if (demo.state !== 'off' && demo.source === 'mic')
    return (
      <div className="mic-ask">
        <p>Your microphone is on. Speak, and choose a voice.</p>
        <Button icon="micOff" onClick={() => (stop(), setAsked(false))}>
          Turn off the microphone
        </Button>
      </div>
    );
  if (!asked)
    return (
      <Button icon="mic" onClick={() => setAsked(true)}>
        Try it with your own voice
      </Button>
    );
  return (
    <div className="mic-ask">
      <p>
        <strong>Put on headphones first,</strong> otherwise the speaker feeds back into the microphone. The sound is changed inside this browser tab. It is not recorded and not sent anywhere, and you can stop at any time.
      </p>
      <div className="row">
        <Button icon="mic" tone="primary" onClick={() => start('mic')}>
          Turn on the microphone
        </Button>
        <Button onClick={() => setAsked(false)}>Not now</Button>
      </div>
    </div>
  );
}

/** Follows the reader while something is playing, so that it can always be stopped. */
export function Bar() {
  const demo = useDemo();
  if (demo.state === 'off') return null;
  return (
    <div className="bar" role="region" aria-label="Demo">
      <div className="wrap">
        <p>
          <span className="live" aria-hidden="true" />
          <strong>{demo.bypass ? 'Original' : nameOf(demo.voice, demo.age)}</strong>
          <span className="bar-source">{demo.state === 'starting' ? 'Starting…' : demo.source === 'mic' ? 'Your microphone, inside this tab only' : 'Clip from LibriVox, public domain'}</span>
        </p>
        <Button icon="bypass" aria-pressed={demo.bypass} onClick={() => setBypass(!demo.bypass)}>
          Original
        </Button>
        <Button icon="stop" onClick={stop}>
          Stop
        </Button>
      </div>
    </div>
  );
}
