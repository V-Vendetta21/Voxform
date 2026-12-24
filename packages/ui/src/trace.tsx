/** Smooth path through signed points (-100 to 100) across a box. */
export function tracePath(points: readonly number[], w: number, h: number, pad = 1): string {
  const mid = h / 2;
  const k = (mid - pad) / 100;
  const dx = w / (points.length - 1);
  let d = `M0 ${(mid - points[0] * k).toFixed(1)}`;
  for (let i = 1; i < points.length; i++) {
    const x = i * dx;
    const y = mid - points[i] * k;
    const px = x - dx;
    const py = mid - points[i - 1] * k;
    d += `Q${px.toFixed(1)} ${py.toFixed(1)} ${((px + x) / 2).toFixed(1)} ${((py + y) / 2).toFixed(1)}`;
  }
  return d;
}

/** What a spoken vowel looks like after a voice, computed by the engine. */
export function VoiceTrace({ points, width = 160, height = 44, className }: { points: readonly number[]; width?: number; height?: number; className?: string }) {
  return (
    <svg className={className} viewBox={`0 0 ${width} ${height}`} preserveAspectRatio="none" aria-hidden="true">
      <path d={tracePath(points, width, height, 2)} fill="none" stroke="currentColor" strokeWidth={1.4} vectorEffect="non-scaling-stroke" strokeLinejoin="round" />
    </svg>
  );
}

/** How a click fades in a space (bars, 1.6 s) and which frequencies pass (line, 60 Hz to 16 kHz). */
export function SpaceTrace({ points, width = 160, height = 44, className }: { points: readonly number[]; width?: number; height?: number; className?: string }) {
  const n = points.length / 2;
  const bars: string[] = [];
  for (let i = 0; i < n; i += 2) {
    const a = Math.max(points[i], points[i + 1] ?? 0) / 100;
    const len = Math.max(0.6, a * (height / 2 - 2));
    const x = ((i + 0.8) * width) / n;
    bars.push(`M${x.toFixed(1)} ${(height / 2 - len).toFixed(1)}V${(height / 2 + len).toFixed(1)}`);
  }
  let line = '';
  for (let i = 0; i < n; i++) {
    line += `${i ? 'L' : 'M'}${((i * width) / (n - 1)).toFixed(1)} ${(height - 2 - (points[n + i] / 100) * (height - 4)).toFixed(1)}`;
  }
  return (
    <svg className={className} viewBox={`0 0 ${width} ${height}`} preserveAspectRatio="none" aria-hidden="true">
      <path d={line} fill="none" stroke="currentColor" strokeWidth={1} opacity={0.38} vectorEffect="non-scaling-stroke" />
      <path d={bars.join('')} fill="none" stroke="currentColor" strokeWidth={1.5} vectorEffect="non-scaling-stroke" />
    </svg>
  );
}
