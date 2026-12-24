import { Icon, Wordmark, type IconName } from '@voxform/ui';
import { listen } from '@tauri-apps/api/event';
import { useEffect, useState } from 'react';
import { call, dismiss, useApp } from './api';
import { useLook } from './look';
import { Lab } from './pages/Lab';
import { SettingsPage } from './pages/Settings';
import { Soundboard } from './pages/Soundboard';
import { Soundspace } from './pages/Soundspace';
import { Timeline } from './pages/Timeline';
import { Voices } from './pages/Voices';
import { Welcome } from './pages/Welcome';
import { Strip } from './Strip';
import { IconButton } from './ui';
import { everywhereNote, trouble } from './words';

export const PAGES = {
  voices: { label: 'Voices', icon: 'voices', Page: Voices },
  timeline: { label: 'Timeline', icon: 'timeline', Page: Timeline },
  lab: { label: 'Voice Lab', icon: 'lab', Page: Lab },
  space: { label: 'Soundspace', icon: 'space', Page: Soundspace },
  board: { label: 'Soundboard', icon: 'board', Page: Soundboard },
  settings: { label: 'Settings', icon: 'settings', Page: SettingsPage },
} satisfies Record<string, { label: string; icon: IconName; Page: (p: { go: Go; sub?: string }) => React.ReactNode }>;

export type PageId = keyof typeof PAGES;
/** Opens a page, optionally at a section or with a preset. */
export type Go = (page: PageId, sub?: string) => void;

export function App() {
  const [at, setAt] = useState<{ page: PageId; sub?: string }>({ page: 'voices' });
  const onboarded = useApp((s) => s.snap.settings.onboarded);
  const go: Go = (page, sub) => setAt({ page, sub });
  useLook();
  useEffect(() => {
    const un = listen<string>('page', ({ payload }) => payload in PAGES && setAt({ page: payload as PageId }));
    return () => void un.then((f) => f());
  }, []);

  if (!onboarded) return <Welcome />;
  const { Page, label } = PAGES[at.page];
  return (
    <div className="shell">
      <nav aria-label="Main">
        <div className="brand">
          <Wordmark height={19} />
        </div>
        {(Object.keys(PAGES) as PageId[]).map((id) => (
          <button key={id} type="button" aria-current={at.page === id ? 'page' : undefined} onClick={() => go(id)}>
            <Icon name={PAGES[id].icon} />
            {PAGES[id].label}
          </button>
        ))}
      </nav>
      <main aria-label={label} key={at.page}>
        <Page go={go} sub={at.sub} />
      </main>
      <Messages go={go} />
      <Strip go={go} />
    </div>
  );
}

/** Everything that went wrong, in one place above the strip. */
export function Messages({ go }: { go?: Go }) {
  const snap = useApp((s) => s.snap);
  const { status, notice } = snap;
  const problems = useApp((s) => s.problems);
  const devices = [trouble('Microphone', status.mic), trouble('Route', status.route), trouble('Headphones', status.monitor), snap.everywhere.state === 'changed' ? everywhereNote(snap) : null].filter((t) => t !== null);
  return (
    <div className="messages" aria-live="polite">
      {status.fault && (
        <p className="msg bad">
          <Icon name="alert" size={16} />
          This voice misbehaved and was switched off to protect your ears. Your own voice is passing through.
          <button type="button" className="link" onClick={() => call('clear_fault')}>
            Try it again
          </button>
        </p>
      )}
      {devices.map((t) => (
        <p key={t} className="msg warn">
          <Icon name="alert" size={16} />
          {t}
          {go && (
            <button type="button" className="link" onClick={() => go('settings', 'audio')}>
              Audio settings
            </button>
          )}
        </p>
      ))}
      {notice && (
        <p className="msg warn">
          <Icon name="info" size={16} />
          {notice}
          <IconButton icon="close" label="Dismiss" size={14} onClick={() => call('dismiss_notice')} />
        </p>
      )}
      {problems.map((p) => (
        <p key={p.id} className={p.good ? 'msg good' : 'msg bad'}>
          <Icon name={p.good ? 'check' : 'alert'} size={16} />
          {p.text}
          <IconButton icon="close" label="Dismiss" size={14} onClick={() => dismiss(p.id)} />
        </p>
      ))}
    </div>
  );
}
