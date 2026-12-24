import '@voxform/ui/tokens.css';
import Lenis from 'lenis';
import 'lenis/dist/lenis.css';
import { StrictMode } from 'react';
import { createRoot, hydrateRoot } from 'react-dom/client';
import { Page } from './Page';
import './site.css';

const root = document.getElementById('root')!;
const page = (
  <StrictMode>
    <Page />
  </StrictMode>
);
if (root.firstElementChild) hydrateRoot(root, page);
else createRoot(root).render(page);

/* Wheel scrolling glides, everything else (keys, scrollbar, touch) stays the browser's own. People who
   asked their system for less motion get plain scrolling. */
const calm = matchMedia('(prefers-reduced-motion: reduce)');
let lenis: Lenis | null = null;
const scroll = () => {
  lenis?.destroy();
  lenis = calm.matches ? null : new Lenis({ autoRaf: true, lerp: 0.13, anchors: true });
};
scroll();
calm.addEventListener('change', scroll);
