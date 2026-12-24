import { useLayoutEffect } from 'react';
import { useSettings } from './api';

/** Puts the appearance settings on the document, where the CSS reads them. */
export function useLook() {
  const { look } = useSettings();
  useLayoutEffect(() => {
    const d = document.documentElement.dataset;
    d.contrast = look.high_contrast ? 'high' : 'normal';
    d.motion = look.motion;
    d.quiet = String(look.quiet);
  }, [look]);
}
