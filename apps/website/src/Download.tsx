import { Icon } from '@voxform/ui';
import { useEffect, useRef, useState } from 'react';
import test from './test-build.json';
import { BRANCH, Code, doc, Out, REPO } from './ui';

interface File {
  name: string;
  browser_download_url: string;
  size: number;
}
interface Release {
  tag_name: string;
  html_url: string;
  draft: boolean;
  prerelease: boolean;
  assets: File[];
}
type Found = { state: 'none' | 'asking' | 'unknown' } | { state: 'release'; release: Release; windows?: File; linux?: File };

const API = 'https://api.github.com/repos/V-Vendetta21/Voxform/releases?per_page=10';
const TRUSTED = `${REPO}/releases/download/`;

/** A release counts only if it is published and holds a file that can be installed. */
export function pick(releases: Release[]): Found {
  for (const release of releases) {
    if (release.draft || release.prerelease) continue;
    const files = release.assets.filter((a) => a.browser_download_url.startsWith(TRUSTED));
    const windows = files.find((a) => /setup\.exe$/i.test(a.name));
    const linux = files.find((a) => /\.(AppImage|deb)$/.test(a.name));
    if (windows || linux) return { state: 'release', release, windows, linux };
  }
  return { state: 'none' };
}

export function Download() {
  const [found, setFound] = useState<Found>({ state: 'none' });
  const box = useRef<HTMLElement>(null);
  useEffect(() => {
    // Asked only when somebody scrolls here.
    const seen = new IntersectionObserver(
      ([e]) => {
        if (!e.isIntersecting) return;
        seen.disconnect();
        setFound({ state: 'asking' });
        fetch(API, { headers: { accept: 'application/vnd.github+json' }, credentials: 'omit', referrerPolicy: 'no-referrer' })
          .then((r) => (r.ok ? r.json() : Promise.reject()))
          .then((r: Release[]) => setFound(pick(r)))
          .catch(() => setFound({ state: 'unknown' }));
      },
      { rootMargin: '400px' },
    );
    seen.observe(box.current!);
    return () => seen.disconnect();
  }, []);
  const ready = found.state === 'release' ? found : null;
  const mb = (f: { size: number }) => `${(f.size / 1e6).toFixed(0)} MB`;

  return (
    <section id="download" className="download" ref={box}>
      <div className="wrap">
        <div className="head">
          <h2>{ready ? `Get Voxform ${ready.release.tag_name.replace(/^v/, '')}` : 'No release yet, but a test build.'}</h2>
          <div role="status">
            {ready ? (
              <>
                <div className="row">
                  {ready.windows && (
                    <a className="btn primary" href={ready.windows.browser_download_url}>
                      Windows installer, {mb(ready.windows)}
                    </a>
                  )}
                  {ready.linux && (
                    <a className="btn" href={ready.linux.browser_download_url}>
                      Linux, {mb(ready.linux)}
                    </a>
                  )}
                </div>
                <p>
                  The installer is not signed yet, so Windows will warn you. Compare the checksum on the <Out href={ready.release.html_url}>release page</Out>.
                </p>
              </>
            ) : (
              <>
                <div className="row">
                  <a className="btn primary" href={`/download/${test.name}`} download>
                    Windows test build, ZIP, {mb(test)}
                  </a>
                </div>
                <p>
                  Voxform {test.version} is in development. A build server installed, started and removed this installer, but nobody has tried its sound on a real Windows computer yet. That is what it is for. Instructions are in the ZIP.
                  {found.state === 'unknown' && ' GitHub did not answer just now, so there may be a release already.'} <Out href={`${REPO}/releases`}>Releases on GitHub</Out>
                </p>
                <p>
                  The installer is not signed, so Windows will warn you. Compare the checksum of the ZIP before you go on. Built on {test.date} from <Out href={`${REPO}/commit/${test.commit}`}>commit {test.commit.slice(0, 7)}</Out>.
                </p>
                <dl className="sum">
                  <dt>SHA-256</dt>
                  <dd>
                    <code>{test.sha256}</code>
                  </dd>
                </dl>
              </>
            )}
          </div>
        </div>
        <p className="phone">
          <Icon name="info" size={18} /> Voxform is an application for computers. Phones do not let an app replace the microphone of other apps.
        </p>
        <table>
          <caption className="sr">Supported systems</caption>
          <thead>
            <tr>
              <th scope="col">System</th>
              <th scope="col">State</th>
              <th scope="col">What you need besides Voxform</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <th scope="row">Windows 10 and 11</th>
              <td>Main target. Installed and tested with live sound through VB-CABLE on a virtual machine. Real sound hardware is still to be tested.</td>
              <td>
                A virtual cable from another maker. Voxform can get <Out href="https://vb-audio.com/Cable/">VB-CABLE</Out> for you and open its setup. It is a driver, so it needs administrator rights and perhaps a restart. <Out href={doc('docs/windows.md')}>Why</Out>
              </td>
            </tr>
            <tr>
              <th scope="row">Linux</th>
              <td>Experimental. Live sound is tested automatically, from the microphone to a second program.</td>
              <td>PulseAudio or PipeWire. Voxform creates the virtual microphone itself.</td>
            </tr>
            <tr>
              <th scope="row">macOS</th>
              <td>Not built and not tested.</td>
              <td />
            </tr>
          </tbody>
        </table>
        <div className="split">
          <div>
            <h3>Build it yourself</h3>
            <p>
              You need Rust and Node.js 22. On Windows also the C++ build tools, on Linux a few libraries. The <Out href={doc('README.md#build-from-source')}>readme</Out> has the full list. The first build takes several minutes.
            </p>
          </div>
          <Code label="Commands to build Voxform">{`git clone ${BRANCH === 'main' ? '' : `--branch ${BRANCH} `}${REPO}.git\ncd Voxform\nnpm install\nnpm run bundle -w apps/desktop`}</Code>
        </div>
      </div>
    </section>
  );
}
