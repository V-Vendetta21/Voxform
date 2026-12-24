/* The built page in a real browser. Needs `npm run build`, and Playwright with Chromium:
   it is looked up globally, so that people who only want the app do not have to download a browser. */

import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import test, { after, before, describe } from 'node:test';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const site = fileURLToPath(new URL('../', import.meta.url));
const root = fileURLToPath(new URL('../../../', import.meta.url));
const REPO = 'https://github.com/V-Vendetta21/Voxform';
const PORT = 4180;
const URL_ = process.env.SITE_URL ?? `http://localhost:${PORT}/`;
let server;
let browser;

before(async () => {
  if (!process.env.SITE_URL) {
    server = spawn(process.execPath, [join(dirname(require.resolve('vite/package.json')), 'bin/vite.js'), 'preview', '--port', String(PORT), '--strictPort'], { cwd: site, stdio: ['ignore', 'ignore', 'inherit'] });
    let up = false;
    for (let i = 0; i < 100 && !up; i++) {
      up = await fetch(URL_).then((r) => r.ok, () => false);
      if (!up) await new Promise((r) => setTimeout(r, 100));
    }
    assert.ok(up, 'The preview server did not start. Stop any other preview of the site, or set SITE_URL to it.');
  }
  browser = await chromium.launch({ args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream'] });
});
after(async () => {
  await browser?.close();
  server?.kill();
});

/** A page that remembers errors, requests and every use of audio or the microphone. */
async function open(t, options = {}, releases = []) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, permissions: ['microphone'], ...options });
  t.after(() => context.close());
  const page = await context.newPage();
  const seen = { errors: [], requests: [] };
  page.on('console', (m) => m.type() === 'error' && seen.errors.push(m.text()));
  page.on('pageerror', (e) => seen.errors.push(e.message));
  page.on('request', (r) => seen.requests.push(r.url()));
  await page.route('https://api.github.com/**', (r) => (releases === null ? r.abort() : r.fulfill({ json: releases, headers: { 'access-control-allow-origin': '*' } })));
  if (options.javaScriptEnabled !== false)
    await page.addInitScript(() => {
      window.used = { contexts: 0, mic: 0, tracks: [] };
      window.AudioContext = class extends window.AudioContext {
        constructor(...a) {
          super(...a);
          window.used.contexts++;
          window.used.last = this;
        }
      };
      window.AudioWorkletNode = class extends window.AudioWorkletNode {
        constructor(ctx, ...a) {
          super(ctx, ...a);
          this.connect((window.used.probe = new AnalyserNode(ctx, { fftSize: 8192 })));
        }
      };
      const get = navigator.mediaDevices?.getUserMedia.bind(navigator.mediaDevices);
      if (get)
        navigator.mediaDevices.getUserMedia = async (c) => {
          window.used.mic++;
          const s = await get(c);
          window.used.tracks.push(...s.getTracks());
          return s;
        };
    });
  await page.goto(URL_);
  return { page, seen, context };
}
const button = (page, name) => page.getByRole('button', { name, exact: typeof name === 'string' });

describe('page', () => {
  test('loads quietly: no errors, no foreign requests, no audio', async (t) => {
    const { page, seen } = await open(t);
    await page.waitForTimeout(500);
    assert.deepEqual(seen.errors, []);
    assert.deepEqual(seen.requests.filter((u) => !u.startsWith(URL_)), []);
    assert.ok(!seen.requests.some((u) => /wasm|mp3|worklet/.test(u)), 'the engine loads only for the demo');
    assert.deepEqual(await page.evaluate(() => [window.used.contexts, window.used.mic]), [0, 0]);
  });

  test('can be read without JavaScript', async (t) => {
    const { page } = await open(t, { javaScriptEnabled: false });
    assert.equal(await page.getByRole('heading', { level: 1 }).innerText(), 'Change your voice while you speak.');
    assert.ok(await page.getByText('Voxform 0.1.0 is in development').isVisible());
  });

  for (const [width, height] of [[320, 640], [390, 844], [768, 1024], [1080, 800], [1440, 900], [2200, 1200]])
    test(`fits ${width} pixels`, async (t) => {
      const { page } = await open(t, { viewport: { width, height } });
      const wide = await page.evaluate(() => {
        const w = document.documentElement.clientWidth;
        const clipped = (e) => e.closest('pre, .sr, .skip');
        return [document.documentElement.scrollWidth - w, ...[...document.querySelectorAll('body *')].filter((e) => !clipped(e) && e.getBoundingClientRect().right > w + 1).map((e) => e.outerHTML.slice(0, 90))];
      });
      assert.deepEqual(wide, [0]);
      if (width < 600) {
        const small = await page.evaluate(() => [...document.querySelectorAll('button, .btn, input, summary')].filter((e) => e.getClientRects().length && e.getBoundingClientRect().height < 38).map((e) => e.outerHTML.slice(0, 80)));
        assert.deepEqual(small, [], 'large enough for a finger');
        assert.ok(await page.getByText('Phones do not let an app replace').isVisible());
      }
    });

  test('passes axe', async (t) => {
    const { page } = await open(t, { reducedMotion: 'reduce', bypassCSP: true });
    await page.addScriptTag({ content: readFileSync(require.resolve('axe-core/axe.min.js'), 'utf8') });
    const { violations } = await page.evaluate(() => window.axe.run());
    assert.deepEqual(violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target).join(' ')}`), []);
  });

  test('links lead somewhere', async (t) => {
    const { page } = await open(t);
    const hrefs = await page.evaluate(() => [...document.querySelectorAll('a[href]')].map((a) => a.getAttribute('href')));
    for (const h of new Set(hrefs)) {
      if (h.startsWith('#')) assert.equal(await page.locator(`[id="${h.slice(1)}"]`).count(), 1, h);
      else if (h.startsWith('/')) assert.equal((await page.request.get(new URL(h, URL_).href)).status(), 200, h);
      else if (/\/(blob|tree)\//.test(h)) {
        const [, path, title] = h.match(/^https:\/\/github\.com\/V-Vendetta21\/Voxform\/(?:blob|tree)\/(?:main|[0-9a-f]{40})\/([^#]*)#?(.*)$/);
        assert.ok(existsSync(root + path), h);
        if (title) assert.ok(readFileSync(root + path, 'utf8').toLowerCase().includes(`## ${title.replaceAll('-', ' ')}`), h);
        // On the real site the files have to be there for visitors, too.
        if (process.env.SITE_URL?.startsWith('https:')) assert.equal((await fetch(h.split('#')[0], { method: 'HEAD' })).status, 200, h);
      }
      else assert.match(h, /^https:\/\/(github\.com\/V-Vendetta21\/Voxform|vb-audio\.com|www\.vb-cable\.com|archive\.org)/, h);
    }
    for (const src of await page.evaluate(() => [...document.images].map((i) => i.src))) assert.equal((await page.request.get(src)).status(), 200, src);
  });

  test('works with the keyboard', async (t) => {
    const { page } = await open(t);
    await page.keyboard.press('Tab');
    assert.equal(await page.evaluate(() => document.activeElement.textContent), 'Skip to the content');
    await page.keyboard.press('Enter');
    const gate = page.getByLabel('Where your voice changes in the picture');
    await gate.focus();
    await page.keyboard.press('ArrowRight');
    assert.equal(await gate.inputValue(), '43');
    const age = page.getByLabel('Position on the Timeline');
    await age.focus();
    await page.keyboard.press('ArrowLeft');
    assert.equal(await page.locator('.tl output').innerText(), '69');
    await page.getByRole('radio', { name: 'Character' }).focus();
    await page.keyboard.press('ArrowRight');
    assert.ok(await button(page, /^Vocoder/).isVisible());
    await page.getByText('What does it cost?').focus();
    await page.keyboard.press('Enter');
    assert.ok(await page.getByText('There is no paid version').isVisible());
  });

  test('scrolls smoothly, and plainly for people who want less motion', async (t) => {
    const { page } = await open(t);
    assert.ok(await page.evaluate(() => document.documentElement.classList.contains('lenis')));
    await page.getByRole('navigation', { name: 'Page' }).getByRole('link', { name: 'Voices' }).click();
    await page.waitForTimeout(1800);
    const top = await page.evaluate(() => document.querySelector('#voices').getBoundingClientRect().top);
    assert.ok(Math.abs(top - 72) < 6, `stops at ${top}`);
    const calm = (await open(t, { reducedMotion: 'reduce' })).page;
    assert.ok(!(await calm.evaluate(() => document.documentElement.classList.contains('lenis'))));
    const picture = () => calm.evaluate(() => document.querySelector('.wave canvas').toDataURL());
    await calm.waitForTimeout(300);
    const first = await picture();
    await calm.waitForTimeout(300);
    assert.equal(await picture(), first, 'the waveform stands still');
  });
});

describe('demo', () => {
  test('plays the clip through the engine and stops', async (t) => {
    const { page, seen } = await open(t);
    await button(page, 'Hear it change').click();
    const bar = page.getByRole('region', { name: 'Demo' });
    await bar.getByText('Clip from LibriVox').waitFor();
    const loud = () =>
      page.evaluate(async () => {
        const data = new Float32Array(window.used.probe.fftSize);
        let peak = 0;
        for (let i = 0; i < 12; i++) {
          window.used.probe.getFloatTimeDomainData(data);
          peak = Math.max(peak, ...data.map(Math.abs));
          await new Promise((r) => setTimeout(r, 100));
        }
        return peak;
      });
    const peak = await loud();
    assert.ok(peak > 0.1 && peak < 0.9, `the clip is heard, at a safe level (${peak})`);
    await page.getByRole('radio', { name: 'Synthetic' }).click();
    await button(page, /^Vocoder/).click();
    await bar.getByText('Vocoder').waitFor();
    await button(page, /^Grand Hall/).click();
    await bar.getByRole('button', { name: 'Original' }).click();
    assert.equal(await bar.locator('strong').innerText(), 'Original');
    assert.equal(await page.evaluate(() => window.used.mic), 0, 'the clip needs no microphone');
    await bar.getByRole('button', { name: 'Stop' }).click();
    await page.waitForFunction(() => window.used.last.state === 'closed');
    assert.equal(await bar.count(), 0);
    assert.deepEqual(seen.errors, []);
  });

  test('the shipped engine changes the voice, and leaves the original alone', async (t) => {
    const { page } = await open(t);
    const result = await page.evaluate(async () => {
      const [bytes, clip] = await Promise.all(['/engine/voxform.wasm', '/audio/peacock-and-crane.mp3'].map((u) => fetch(u).then((r) => r.arrayBuffer())));
      const render = async (more) => {
        const ctx = new OfflineAudioContext(1, 48_000 * 4, 48_000);
        await ctx.audioWorklet.addModule('/engine/worklet.js');
        const node = new AudioWorkletNode(ctx, 'voxform', { outputChannelCount: [2], processorOptions: { bytes, age: 30, space: '', bypass: false, ...more } });
        const source = new AudioBufferSourceNode(ctx, { buffer: await ctx.decodeAudioData(clip.slice(0)) });
        source.connect(node).connect(ctx.destination);
        source.start();
        const input = source.buffer.getChannelData(0);
        return [input, (await ctx.startRendering()).getChannelData(0)];
      };
      // The best match between input and output over all delays up to 60 ms.
      const match = ([a, b]) => {
        let best = 0;
        for (let d = 0; d < 2880; d++) {
          let [ab, aa, bb] = [0, 0, 0];
          for (let i = 48_000; i < 96_000; i += 3) (ab += a[i] * b[i + d]), (aa += a[i] ** 2), (bb += b[i + d] ** 2);
          best = Math.max(best, ab / Math.sqrt(aa * bb || 1));
        }
        return best;
      };
      return { original: match(await render({ voice: 'core.deep', bypass: true })), deep: match(await render({ voice: 'core.deep' })), old: match(await render({ voice: 'timeline.decades', age: 90 })) };
    });
    t.diagnostic(JSON.stringify(result));
    assert.ok(result.original > 0.99, JSON.stringify(result));
    // Without an effect the match would be about 0.7, because of the engine's low cut.
    assert.ok(result.deep < 0.5 && result.deep > 0, JSON.stringify(result));
    assert.ok(result.old < 0.5 && result.old > 0, JSON.stringify(result));
  });

  test('asks before it opens the microphone, and closes it at once', async (t) => {
    const { page, seen } = await open(t);
    await button(page, 'Try it with your own voice').click();
    assert.ok(await page.getByText('Put on headphones first').isVisible());
    assert.equal(await page.evaluate(() => window.used.mic), 0);
    await button(page, 'Turn on the microphone').click();
    await page.getByText('Your microphone, inside this tab only').waitFor();
    const before = seen.requests.length;
    await page.waitForTimeout(600);
    await button(page, 'Turn off the microphone').click();
    assert.deepEqual(await page.evaluate(() => window.used.tracks.map((t) => t.readyState)), ['ended']);
    assert.equal(seen.requests.length, before, 'nothing is sent while it is on');
    assert.deepEqual(seen.errors, []);
  });

  test('says why there is no microphone', async (t) => {
    const { page } = await open(t);
    await page.evaluate(() => (navigator.mediaDevices.getUserMedia = () => Promise.reject(new DOMException('', 'NotAllowedError'))));
    await button(page, 'Try it with your own voice').click();
    await button(page, 'Turn on the microphone').click();
    await page.getByRole('alert').getByText('did not allow the microphone').waitFor();
  });
});

describe('download', () => {
  const file = (name, from = REPO) => ({ name, size: 5_000_000, browser_download_url: `${from}/releases/download/v0.2.0/${name}` });
  const release = (assets, more = {}) => ({ tag_name: 'v0.2.0', html_url: `${REPO}/releases/tag/v0.2.0`, draft: false, prerelease: false, assets, ...more });
  const heading = async (t, releases) => {
    const { page } = await open(t, {}, releases);
    await page.locator('#download').scrollIntoViewIfNeeded();
    await page.waitForTimeout(400);
    return { page, text: await page.locator('#download h2').innerText() };
  };

  test('offers only a test build before there is a release', async (t) => {
    for (const r of [[], null, [release([])], [release([file('Voxform_setup.exe')], { draft: true })], [release([file('Voxform_setup.exe', 'https://github.com/someone/else')])], [release([file('source.zip')])]]) {
      const { page, text } = await heading(t, r);
      assert.match(text, /^No release yet/);
      const offered = page.locator('#download a.btn');
      assert.equal(await offered.count(), 1);
      assert.match(await offered.innerText(), /test build/);
      assert.match(await page.locator('#download').innerText(), /not signed[^]*SHA-256/);
    }
  });

  test('serves exactly the test build it describes', async (t) => {
    const { page } = await open(t);
    const link = page.locator('#download a.btn');
    const r = await page.request.get(new URL(await link.getAttribute('href'), page.url()).href);
    assert.equal(r.status(), 200);
    const zip = await r.body();
    assert.equal(createHash('sha256').update(zip).digest('hex'), await page.locator('#download dd').innerText());
    assert.equal(`${(zip.length / 1e6).toFixed(0)} MB`, (await link.innerText()).split(', ').at(-1));
    for (const name of ['READ ME FIRST.txt', '_x64-setup.exe']) assert.ok(zip.includes(name), name);
  });

  test('offers a published installer', async (t) => {
    const { page, text } = await heading(t, [release([file('Voxform_0.2.0_x64-setup.exe'), file('voxform.AppImage')])]);
    assert.equal(text, 'Get Voxform 0.2.0');
    assert.doesNotMatch(await page.locator('#download').innerText(), /test build/i);
    assert.equal(await page.getByRole('link', { name: 'Windows installer, 5 MB' }).getAttribute('href'), `${REPO}/releases/download/v0.2.0/Voxform_0.2.0_x64-setup.exe`);
  });
});
