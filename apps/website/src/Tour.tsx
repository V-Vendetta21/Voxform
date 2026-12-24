import { useState } from 'react';

const SHOTS = [
  { id: 'voices', name: 'Voices', w: 1060, h: 720, text: 'Search, filter and pin. Voices are matched in loudness, and a change in the middle of a word is a short crossfade, not a gap.', alt: 'The Voices page: a grid of voices with waveforms, Deep is selected. Below, a status strip shows microphone, voice, soundspace and route with levels.' },
  { id: 'timeline', name: 'Timeline', w: 1060, h: 720, text: 'Drag through the graph while you speak. Any position can be saved as a voice of its own.', alt: 'The Timeline page at position 70 with its curves and a list of all values.' },
  { id: 'lab', name: 'Voice Lab', w: 1060, h: 720, text: 'Build a chain from 16 stages. Undo, compare with your own voice, and see what it costs in processor time and delay.', alt: 'The Voice Lab with a chain of five stages. The Ring / shift stage is open with its sliders.' },
  { id: 'soundspace', name: 'Soundspace', w: 1060, h: 720, text: 'Rooms and devices on the left. Noise suppression, gate, levelling and equaliser for the microphone on the right.', alt: 'The Soundspace page with Grand Hall selected and the microphone clean-up panel.' },
  { id: 'soundboard', name: 'Soundboard', w: 1060, h: 720, text: 'Your own files, trimmed and on shortcuts. Each one goes to everyone, through your voice, or only to your headphones.', alt: 'The Soundboard page with two imported sounds.' },
  { id: 'overlay', name: 'Overlay', w: 348, h: 272, text: 'A small window that stays above windowed and borderless games. Clicks can pass through it. It touches no game, and it cannot cover exclusive fullscreen.', alt: 'The expanded overlay with six voice buttons and a Timeline slider.' },
] as const;

export function Tour() {
  const [at, setAt] = useState(0);
  const s = SHOTS[at];
  return (
    <section id="app" className="tour">
      <div className="wrap">
        <div className="head">
          <h2>Everything in reach, nothing in the way.</h2>
          <p>The strip at the bottom always shows where your voice goes, and whether it arrives.</p>
        </div>
        <div className="tour-body">
          <ol>
            {SHOTS.map((x, i) => (
              <li key={x.id}>
                <button type="button" aria-expanded={i === at} onClick={() => setAt(i)}>
                  {x.name}
                </button>
                {i === at && <p>{x.text}</p>}
              </li>
            ))}
          </ol>
          <figure className={s.id === 'overlay' ? 'small' : undefined}>
            {s.id === 'overlay' ? (
              <img key={s.id} src="/shots/overlay.webp" width={s.w} height={s.h} alt={s.alt} />
            ) : (
              <img key={s.id} src={`/shots/${s.id}-1060.webp`} srcSet={`/shots/${s.id}-1060.webp 1060w, /shots/${s.id}-2120.webp 2120w`} sizes="(max-width: 900px) 94vw, 860px" width={s.w} height={s.h} alt={s.alt} loading="lazy" />
            )}
            <figcaption>Screenshot of version 0.1.0, running on Linux</figcaption>
          </figure>
        </div>
      </div>
    </section>
  );
}
