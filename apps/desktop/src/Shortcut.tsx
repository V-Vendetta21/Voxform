import { useEffect, useState } from 'react';
import { call, report, useApp, useSettings } from './api';
import { cx, IconButton } from './ui';
import { comboOf } from './words';

/** Records a key combination. The backend decides whether it is acceptable. */
export function Shortcut({ action, label }: { action: string; label: string }) {
  const combo = useSettings().hotkeys.map[action];
  const error = useApp((a) => a.snap.shortcut_errors[action]);
  const [recording, setRecording] = useState(false);

  useEffect(() => {
    if (!recording) return;
    void call('capture_shortcut', { active: true });
    const key = async (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.code === 'Escape' && !e.ctrlKey && !e.altKey && !e.shiftKey) return setRecording(false);
      const c = comboOf(e);
      if (!c) return;
      setRecording(false);
      const caution = await call<string | null>('set_shortcut', { action, combo: c });
      if (caution) report(caution);
    };
    const stop = () => setRecording(false);
    addEventListener('keydown', key, true);
    addEventListener('blur', stop);
    return () => {
      removeEventListener('keydown', key, true);
      removeEventListener('blur', stop);
      void call('capture_shortcut', { active: false });
    };
  }, [recording, action]);

  return (
    <span className="shortcut">
      <button type="button" className={cx('keys', recording && 'recording', error && 'bad')} aria-label={`Shortcut for ${label}: ${combo ?? 'none'}`} onClick={() => setRecording(!recording)}>
        {recording ? 'Press keys, Esc cancels' : (combo ?? 'Set')}
      </button>
      <IconButton icon="close" size={14} label={`Remove shortcut for ${label}`} disabled={!combo} onClick={() => call('set_shortcut', { action, combo: null })} />
      {error && <small className="bad">{error}</small>}
    </span>
  );
}
