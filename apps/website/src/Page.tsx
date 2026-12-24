import { Icon, Mark, Wordmark } from '@voxform/ui';
import type { ReactNode } from 'react';
import { Download } from './Download';
import example from './example.json?raw';
import { SpaceSection, TimelineSection, VoiceSection } from './Explore';
import { Bar, Hero } from './Hero';
import { engine } from './library';
import { Tour } from './Tour';
import { Code, doc, folder, Out, REPO } from './ui';

const NAV = [
  ['#app', 'The app'],
  ['#timeline', 'Timeline'],
  ['#spaces', 'Soundspace'],
  ['#voices', 'Voices'],
  ['#privacy', 'Privacy'],
  ['#build', 'Contribute'],
] as const;

const USES: [string, ReactNode][] = [
  ['In a game', 'Five pinned voices sit on Ctrl+Shift+F1 to F5. You switch without leaving the game, and the overlay shows what the others hear.'],
  ['On a stream', 'Give a character its own voice and its own room. Soundboard clips go to the stream, or only to your headphones.'],
  ['In a call', 'Leave the effects off and keep the clean-up: noise suppression, levelling, and a voice called Call Clarity for bad speakers.'],
  ['For a recording', 'The command-line tool runs whole WAV files through the same engine. Useful for game dialogue, animation and audio drama.'],
];

const FAQ: [string, ReactNode][] = [
  ['Can I download it now?', <>There is a <a href="#download">test build for Windows</a>, but no release yet. The app works and is tested automatically, but nobody has tried its sound on a real Windows computer. If you do, tell us <Out href={`${REPO}/issues`}>on GitHub</Out> how it went.</>],
  ['What does it cost?', 'Nothing. There is no paid version, no advertising and no account.'],
  ['Why do I need a virtual cable on Windows?', <>Other applications can only pick a microphone that comes from a driver. Voxform has no driver of its own, because a safe one has to be signed through Microsoft. So it plays into a cable by another maker. If you have none, Voxform gets VB-CABLE from VB-Audio when you press a button, checks the file and opens their setup. It is a donationware, all participations are welcome: <Out href="https://www.vb-cable.com">www.vb-cable.com</Out>. <Out href={doc('docs/windows.md')}>More about that</Out></>],
  ['Do I have to set up every application?', 'No. One switch makes Voxform the default microphone of your computer while it is on. Discord, OBS, browsers and games that use the default microphone follow. If you once picked a certain microphone in a program, set it to “Default” there. When you turn Voxform off, your own microphone is back.'],
  ['How long is the delay?', <>From microphone to the other application we measured 32 ms with the default setting and 19 ms with the lowest, on Linux with virtual sound devices. Voices that shift pitch add up to 17 ms. Your sound card adds its own share. The app shows its estimate for your computer. <Out href={doc('docs/verification.md')}>All measurements</Out></>],
  ['Will a game ban me for it?', 'Voxform does not touch games. It does not read their memory, inject code or hook their graphics. To a game, it looks like a microphone. Some competitions still forbid voice changers, so check their rules.'],
  ['Can it sound like a certain celebrity?', 'No, and that will not change. Voices are effects made from settings, not copies of people.'],
  ['Does it use artificial intelligence?', 'Voices do not. They are classic signal processing. The optional noise suppression uses a small neural network that runs on your computer.'],
  ['Is there a version for phones?', 'No. Phones do not let one app replace the microphone of another. The demo on this page does run in a mobile browser.'],
];

export function Page() {
  return (
    <>
      <a className="skip" href="#main">
        Skip to the content
      </a>
      <header className="top">
        <div className="wrap">
          <a href="#top" className="home" aria-label="Voxform, to the top">
            <Wordmark height={22} />
          </a>
          <nav aria-label="Page">
            {NAV.map(([href, label]) => (
              <a key={href} href={href}>
                {label}
              </a>
            ))}
          </nav>
          <a className="btn" href={folder()} rel="noreferrer">
            <Icon name="code" size={18} /> Source
          </a>
        </div>
      </header>
      <main id="main" tabIndex={-1}>
        <Hero />
        <Tour />
        <section id="uses" className="uses">
          <div className="wrap">
            <h2>Where people need another voice</h2>
            <dl>
              {USES.map(([name, text]) => (
                <div key={name}>
                  <dt>{name}</dt>
                  <dd>{text}</dd>
                </div>
              ))}
            </dl>
          </div>
        </section>
        <TimelineSection />
        <SpaceSection />
        <VoiceSection />
        <Privacy />
        <section id="build" className="build">
          <div className="wrap split">
            <div>
              <h2>A voice is a text file.</h2>
              <p>It names effect stages and their settings, and the engine does the rest. That is why a new voice needs less than two kilobytes, and why importing one cannot run anything on your computer.</p>
              <ol className="steps">
                <li>
                  Build it by ear in Voice Lab and export it, or start from a <Out href={folder('templates')}>template</Out>.
                </li>
                <li>
                  Check the file with one command. The <Out href={doc('docs/presets.md')}>preset guide</Out> explains every field.
                </li>
                <li>
                  Open a pull request. Accepted voices go into a <Out href={doc('docs/weekly-packs.md')}>weekly pack</Out> under your name, and people install them without updating the app.
                </li>
              </ol>
              <p>
                The rest of Voxform is open as well: engine, app and this page. <Out href={doc('CONTRIBUTING.md')}>How to contribute</Out>
              </p>
            </div>
            <Code label="Example of a voice file">{example.trim()}</Code>
          </div>
        </section>
        <Download />
        <section id="faq" className="faq">
          <div className="wrap split">
            <h2>Questions</h2>
            <div>
              {FAQ.map(([q, a]) => (
                <details key={q}>
                  <summary>
                    {q}
                    <Icon name="plus" size={18} />
                  </summary>
                  <p>{a}</p>
                </details>
              ))}
            </div>
          </div>
        </section>
      </main>
      <footer>
        <div className="wrap">
          <div>
            <Mark size={40} title="Voxform" />
            <p>
              Version {engine}, in development
              <br />
              MIT licence, voices CC0
            </p>
          </div>
          <nav aria-label="Project">
            <h3>Project</h3>
            <Out href={folder()}>Source code</Out>
            <Out href={doc('CHANGELOG.md')}>Changelog</Out>
            <Out href={doc('docs/roadmap.md')}>Roadmap</Out>
            <Out href={doc('docs/verification.md')}>What was tested</Out>
          </nav>
          <nav aria-label="Documentation">
            <h3>Documentation</h3>
            <Out href={doc('README.md')}>Build and first steps</Out>
            <Out href={doc('docs/windows.md')}>Windows and virtual cables</Out>
            <Out href={doc('docs/presets.md')}>Write a voice</Out>
            <Out href={doc('docs/architecture.md')}>Architecture</Out>
          </nav>
          <nav aria-label="Contact and policies">
            <h3>Contact and policies</h3>
            <Out href={`${REPO}/issues`}>Report a problem</Out>
            <Out href={doc('SECURITY.md')}>Security and privacy</Out>
            <Out href={doc('CODE_OF_CONDUCT.md')}>Code of conduct</Out>
            <Out href={doc('THIRD_PARTY_NOTICES.md')}>Work by others</Out>
          </nav>
          <p className="fine">
            Voices are effects. Do not use them to deceive or harass anyone, and say so when it matters that people are not hearing your natural voice. Smooth scrolling by Lenis. The switch above the voices is adapted from Layerwake. Fonts are Hanken Grotesk and Martian Mono. <a href="/licenses.txt">Licence texts</a>
          </p>
        </div>
      </footer>
      <Bar />
    </>
  );
}

function Privacy() {
  return (
    <section id="privacy" className="privacy">
      <div className="wrap">
        <div className="head">
          <h2>Your voice never leaves the line.</h2>
          <p>Sound comes in, is changed in memory, and goes out to the application you chose. Two connections are missing on purpose.</p>
        </div>
        <div className="path" role="img" aria-label="Diagram: microphone to Voxform, in memory, to your application. Disk and internet are not connected.">
          <span>Microphone</span>
          <i />
          <span className="mid">
            Voxform <small>in memory, a few milliseconds at a time</small>
          </span>
          <i />
          <span>Your game or call</span>
          <span className="cut disk">Disk</span>
          <span className="cut net">Internet</span>
        </div>
        <ul className="facts">
          <li>
            <h3>No recordings</h3>
            <p>Microphone sound is never written to a file. There is no hidden setting that changes that.</p>
          </li>
          <li>
            <h3>No telemetry</h3>
            <p>The app reports nothing. It goes online only when you look for new voices or let it fetch VB-CABLE, or if you turn on a daily check.</p>
          </li>
          <li>
            <h3>No microphone without you</h3>
            <p>It opens when you turn the voice changer on and closes when you turn it off. The app shows which, at all times.</p>
          </li>
          <li>
            <h3>This page, too</h3>
            <p>No cookies and no analytics. The demo works inside your browser. Two companies see that you visit, as with any website: Vercel, which hosts this page, and GitHub, which the page asks whether a download exists.</p>
          </li>
        </ul>
        <p>
          You do not have to believe this. <Out href={doc('SECURITY.md')}>Read the promises</Out> and <Out href={folder('engine')}>the code behind them</Out>.
        </p>
      </div>
    </section>
  );
}
