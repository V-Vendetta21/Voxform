/* The mark is five strokes of a waveform whose lower ends draw a V. The x of the wordmark is a
   wave crossing its own mirror image: the same voice, turned into another. */

const BARS = [
  [3, 3.5, 11.5],
  [7.5, 7, 16.5],
  [12, 11, 21],
  [16.5, 7, 16.5],
  [21, 3.5, 11.5],
] as const;

export function Mark({ size = 24, title }: { size?: number; title?: string }) {
  return (
    <svg viewBox="0 0 24 24" width={size} height={size} role={title ? 'img' : undefined} aria-label={title} aria-hidden={title ? undefined : true}>
      {BARS.map(([x, a, b], i) => (
        <path key={x} d={`M${x} ${a}V${b}`} stroke={i === 2 ? 'var(--accent)' : 'currentColor'} strokeWidth={2.6} strokeLinecap="round" />
      ))}
    </svg>
  );
}

export function Wordmark({ height = 24 }: { height?: number }) {
  return (
    <svg viewBox="0 0 236 48" height={height} width={(height * 236) / 48} fill="none" stroke="currentColor" strokeWidth={6} strokeLinecap="round" strokeLinejoin="round" role="img" aria-label="Voxform">
      <path d="M4 16 15 41 26 16" />
      <circle cx="48" cy="28.5" r="12.5" />
      <path d="M72 41c12 0 12-25 25-25" />
      <path d="M72 16c12 0 12 25 25 25" stroke="var(--accent)" />
      <path d="M122 7.5c-8-2-12 1.5-12 8.5v25M104 18.5h16" />
      <circle cx="140" cy="28.5" r="12.5" />
      <path d="M165 41V16M165 27c0-7 4-11 12-11" />
      <path d="M189 41V16M189 26.5c0-6.5 3-10.5 9-10.5s9 4 9 10.5V41M207 26.5c0-6.5 3-10.5 9-10.5s9 4 9 10.5V41" />
    </svg>
  );
}
