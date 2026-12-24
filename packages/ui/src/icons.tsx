import type { SVGProps } from 'react';

/* One grid (20), one stroke, square ends. Shapes borrow from signal paths rather than from the
   usual interface set. */
const PATHS = {
  voices: 'M3 8v4M6.5 5v10M10 2.5v15M13.5 6v8M17 8.5v3',
  timeline: 'M2.5 14.5h15M2.5 11c3 0 3.5-6 7-6s4 8 8 8M9.5 2.5v14.5',
  lab: 'M2 10h3M8.5 10h3M15 10h3M5 7.5h3.5v5H5zM11.5 7.5H15v5h-3.5zM6.7 7.5V4h6.6v3.5',
  space: 'M3 17V3h14M7 17V7h10M11 17v-6h6',
  board: 'M3 3h6v6H3zM11 3h6v6h-6zM3 11h6v6H3zM12.5 12v4l3.5-2z',
  settings: 'M3 5.5h8M15 5.5h2M3 14.5h2M9 14.5h8M11 3.5h4v4h-4zM5 12.5h4v4H5z',
  mic: 'M7.5 3h5v8h-5zM4.5 9v1.5c0 2 1.5 4 5.5 4s5.5-2 5.5-4V9M10 14.5V18',
  micOff: 'M7.5 6V3h5v8M7.5 9.5V11h2M4.5 9v1.5c0 2 1.5 4 5.5 4M15.5 9v1.5M10 14.5V18M3 3l14 14',
  bypass: 'M2 10h4M14 10h4M6 10c0-7 8-7 8 0M7.5 8.5h5v5h-5z',
  power: 'M10 2.5v7M5.8 5.3a6 6 0 1 0 8.4 0',
  monitor: 'M3.5 12v-2a6.5 6.5 0 0 1 13 0v2M2.5 12h3.5v5H2.5zM14 12h3.5v5H14z',
  route: 'M2.5 10h5M12.5 10h5M7.5 6.5v7M12.5 6.5v7M7.5 8h2.5v4H7.5',
  pin: 'M6.5 3h7M8 3v5l-2.5 3h9L12 8V3M10 11v6.5',
  search: 'M8.5 3.5a5 5 0 1 0 0 10 5 5 0 0 0 0-10zM12.3 12.3 17 17',
  play: 'M6 4l10 6-10 6z',
  stop: 'M5 5h10v10H5z',
  plus: 'M10 4v12M4 10h12',
  minus: 'M4 10h12',
  close: 'M5 5l10 10M15 5 5 15',
  check: 'M4 10.5 8 14.5 16 5.5',
  trash: 'M3.5 5.5h13M8 5.5V3h4v2.5M5.5 5.5 6.3 17h7.4l.8-11.5M8.5 9v5M11.5 9v5',
  copy: 'M7 7V3h10v10h-4M3 7h10v10H3z',
  export: 'M10 12V3M6.5 6 10 2.5 13.5 6M3.5 11.5V17h13v-5.5',
  import: 'M10 3v9M6.5 9 10 12.5 13.5 9M3.5 11.5V17h13v-5.5',
  undo: 'M4 8h8.5a4 4 0 0 1 0 8H8M7.5 4.5 4 8l3.5 3.5',
  redo: 'M16 8H7.5a4 4 0 0 0 0 8H12M12.5 4.5 16 8l-3.5 3.5',
  code: 'M7 4.5 2.5 10 7 15.5M13 4.5l4.5 5.5-4.5 5.5',
  up: 'M4.5 12.5 10 7l5.5 5.5',
  down: 'M4.5 7.5 10 13l5.5-5.5',
  left: 'M12.5 4.5 7 10l5.5 5.5',
  right: 'M7.5 4.5 13 10l-5.5 5.5',
  grip: 'M7.5 4v.5M7.5 9.7v.5M7.5 15.5v.5M12.5 4v.5M12.5 9.7v.5M12.5 15.5v.5',
  alert: 'M10 3 18 17H2zM10 8v4.5M10 14.3v.7',
  info: 'M10 2.5a7.5 7.5 0 1 0 0 15 7.5 7.5 0 0 0 0-15zM10 9v5M10 6v.7',
  external: 'M8 4H3.5v12.5H16V12M11.5 3H17v5.5M17 3l-8 8',
  window: 'M2.5 4h15v12h-15zM2.5 7.5h15',
  expand: 'M4 7.5 10 13l6-5.5',
  collapse: 'M4 12.5 10 7l6 5.5',
  through: 'M3 3h9v5M3 3v9h5M8.5 8.5l8.5 3-3.7 1.8L11.5 17z',
  reset: 'M4 4v4h4M4.3 8a6.3 6.3 0 1 1-.5 4',
  tag: 'M3 3h7l7 7-7 7-7-7zM6.8 6.8h.1',
  folder: 'M2.5 5h5.5l1.5 2h8v9h-15z',
  key: 'M2.5 5h15v10h-15zM5.5 8h.1M8.5 8h.1M11.5 8h.1M14.5 8h.1M6 12h8',
} as const;

export type IconName = keyof typeof PATHS;

export function Icon({ name, size = 20, ...rest }: { name: IconName; size?: number } & SVGProps<SVGSVGElement>) {
  return (
    <svg
      viewBox="0 0 20 20"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth={1.5}
      strokeLinejoin="miter"
      aria-hidden="true"
      focusable="false"
      {...rest}
    >
      <path d={PATHS[name]} />
    </svg>
  );
}
