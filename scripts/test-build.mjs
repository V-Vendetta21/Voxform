/* Packs an installer from CI into a ZIP for testers and tells the website about it.

     node scripts/test-build.mjs Voxform_0.1.0_x64-setup.exe <commit it was built from>

   Take the installer from a green run: the job "Windows installer" installed and started that very file. */
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const [, , path, ref] = process.argv;
const version = /^Voxform_(\d+\.\d+\.\d+)_x64-setup\.exe$/.exec(basename(path ?? ''))?.[1];
if (!version || !ref) throw new Error('Usage: node scripts/test-build.mjs Voxform_<version>_x64-setup.exe <commit>');
if (readFileSync(path).subarray(0, 2).toString() !== 'MZ') throw new Error('This is not a Windows program.');

const root = fileURLToPath(new URL('..', import.meta.url));
const git = (...a) => execFileSync('git', a, { cwd: root, encoding: 'utf8' }).trim();
const commit = git('rev-parse', '--verify', `${ref}^{commit}`);
const date = new Date(git('show', '-s', '--format=%cI', commit));
const day = date.toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric', timeZone: 'UTC' });

const text = readFileSync(join(root, 'scripts/test-build.txt'), 'utf8').replace(/\{(\w+)\}/g, (_, key) => ({
  version,
  date: day,
  commit: commit.slice(0, 7),
  installer: basename(path),
  checklist: `https://github.com/V-Vendetta21/Voxform/blob/${commit}/docs/manual-test-checklist.md`,
})[key]);

const name = `Voxform-${version}-test-${commit.slice(0, 7)}-windows.zip`;
const out = join(root, 'apps/website/public/download');
const work = mkdtempSync(join(tmpdir(), 'voxform-'));
copyFileSync(path, join(work, basename(path)));
writeFileSync(join(work, 'READ ME FIRST.txt'), text.replace(/\r?\n/g, '\r\n'));
const files = ['READ ME FIRST.txt', basename(path)];
// The time of the commit, so that packing the same installer twice gives the same ZIP.
for (const f of files) utimesSync(join(work, f), date, date);
// Only the newest test build is offered.
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
execFileSync('zip', ['-X', '-9', '-q', join(out, name), ...files], { cwd: work, env: { ...process.env, TZ: 'UTC' } });
rmSync(work, { recursive: true });

const sha256 = createHash('sha256').update(readFileSync(join(out, name))).digest('hex');
const info = { name, version, commit, date: day, size: statSync(join(out, name)).size, sha256 };
writeFileSync(join(root, 'apps/website/src/test-build.json'), `${JSON.stringify(info, null, 2)}\n`);
console.log(info);
