import { useEffect, useRef, useState } from 'react';
import { plain, traceOf } from './library';
import { HISTORY, history, useDemo } from './player';

/** Seconds a sound needs to cross the picture. */
const CROSSING = 3.2;
/** Width of one trace (about three vocal cycles) in CSS pixels. */
const TILE = 300;
const POINTS = 96;

/** Endless version of a trace: its end is blended into its beginning. */
function endless(t: readonly number[]): Float32Array {
  const mix = 14;
  const n = POINTS - mix;
  return Float32Array.from({ length: n }, (_, i) => (i < mix ? t[i] * (i / mix) + t[n + i] * (1 - i / mix) : t[i]) / 100);
}
/** Reads between the points on a smooth (Catmull-Rom) curve. */
const read = (w: Float32Array, at: number) => {
  const n = w.length;
  const x = ((((at / TILE) % 1) + 1) % 1) * n;
  const i = Math.floor(x);
  const t = x - i;
  const [a, b, c, d] = [w[(i + n - 1) % n], w[i % n], w[(i + 1) % n], w[(i + 2) % n]];
  return b + 0.5 * t * (c - a + t * (2 * a - 5 * b + 4 * c - d + t * (3 * (b - c) + d - a)));
};

/** Your voice on the left, the chosen one on the right of a gate that can be moved. */
export function Wave() {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [gate, setGate] = useState(42);
  const demo = useDemo();
  const live = useRef({ demo, gate });
  live.current = { demo, gate };
  const wakeRef = useRef(() => {});

  useEffect(() => {
    const el = canvas.current!;
    const g = el.getContext('2d')!;
    const css = getComputedStyle(document.documentElement);
    const color = (name: string) => css.getPropertyValue(name).trim();
    const [dim, bright, accent, signal] = ['--text-3', '--text', '--accent-text', '--signal'].map(color);
    const still = matchMedia('(prefers-reduced-motion: reduce)');
    let w = 0;
    let h = 0;
    let dpr = 1;
    let visible = true;
    let frame = 0;
    let last = 0;
    let travel = 0;
    let energy = 0;
    const from = endless(plain);
    // The right side moves over to a new voice instead of jumping.
    const to = endless(traceOf(live.current.demo.voice, live.current.demo.age));
    let target = to;
    let key = '';

    const draw = (now: number) => {
      frame = 0;
      const dt = Math.min(0.05, (now - last) / 1000 || 0);
      last = now;
      const { demo: d, gate: at } = live.current;
      const on = d.state === 'on';
      const k = `${d.voice} ${d.age} ${d.bypass}`;
      if (k !== key) {
        key = k;
        target = endless(d.bypass ? plain : traceOf(d.voice, d.age));
      }
      let moving = false;
      const ease = still.matches ? 1 : 1 - Math.exp(-dt * 9);
      for (let i = 0; i < to.length; i++) {
        const diff = target[i] - to[i];
        if (Math.abs(diff) > 0.002) moving = true;
        to[i] += diff * ease;
      }
      energy += ((on ? 1 : 0) - energy) * (still.matches ? 1 : 1 - Math.exp(-dt * 6));
      if (!still.matches) travel += (dt * w) / CROSSING;

      g.setTransform(dpr, 0, 0, dpr, 0, 0);
      g.clearRect(0, 0, w, h);
      const mid = h / 2;
      const size = Math.min(h * 0.44, 190);
      const x0 = (at / 100) * w;
      const soft = 34;
      const y = (x: number) => {
        const m = Math.min(1, Math.max(0, (x - x0 + soft) / (2 * soft)));
        const mix = m * m * (3 - 2 * m);
        const shape = read(from, x - travel) * (1 - mix) + read(to, x - travel) * mix;
        // While sound is playing, its real loudness travels through the picture.
        const past = Math.min(HISTORY - 1, Math.floor(((x / w) * CROSSING) / 0.0107));
        const loud = Math.min(1, (history.before[past] * (1 - mix) + history.after[past] * mix) * 1.7);
        const calm = 0.62;
        return mid - shape * size * (calm + (0.06 + loud - calm) * energy);
      };
      const line = (a: number, b: number, stroke: string, width: number) => {
        g.beginPath();
        for (let x = a; x <= b; x += 1.5) x === a ? g.moveTo(x, y(x)) : g.lineTo(x, y(x));
        g.strokeStyle = stroke;
        g.lineWidth = width;
        g.lineJoin = 'round';
        g.stroke();
      };
      line(-2, x0, on ? bright : dim, 2);
      line(x0, w + 2, on ? signal : accent, 2.6);
      if (visible && (!still.matches || moving || on)) frame = requestAnimationFrame(draw);
    };
    const wake = () => {
      if (!frame) frame = requestAnimationFrame(draw);
    };
    wakeRef.current = wake;
    const size = new ResizeObserver(([e]) => {
      w = e.contentRect.width;
      h = e.contentRect.height;
      dpr = Math.min(2, devicePixelRatio || 1);
      el.width = Math.round(w * dpr);
      el.height = Math.round(h * dpr);
      wake();
    });
    size.observe(el);
    const seen = new IntersectionObserver(([e]) => {
      visible = e.isIntersecting;
      if (visible) wake();
    });
    seen.observe(el);
    still.addEventListener('change', wake);
    return () => {
      cancelAnimationFrame(frame);
      size.disconnect();
      seen.disconnect();
      still.removeEventListener('change', wake);
    };
  }, []);
  useEffect(() => wakeRef.current(), [demo, gate]);

  return (
    <div className="wave" style={{ '--gate': `${gate}%` } as React.CSSProperties}>
      <canvas ref={canvas} aria-hidden="true" />
      <div className="wave-gate" aria-hidden="true">
        <svg viewBox="0 0 40 40" width="40" height="40" fill="none" strokeWidth="5.5" strokeLinecap="round">
          <path d="M6 34c14 0 14-28 28-28" stroke="var(--text)" />
          <path d="M6 6c14 0 14 28 28 28" stroke="var(--accent)" />
        </svg>
      </div>
      <input type="range" min={8} max={92} value={gate} onChange={(e) => setGate(+e.target.value)} aria-label="Where your voice changes in the picture" aria-valuetext={`${gate} % from the left`} />
    </div>
  );
}
