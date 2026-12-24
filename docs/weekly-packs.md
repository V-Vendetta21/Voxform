# Weekly voice packs

A pack is a JSON file with one or more presets. Packs are released separately from the application, so a
new voice does not need a new version of Voxform. **Nothing is published automatically.** A maintainer
makes a pack, reviews it and merges it.

## Publish a pack

1. Create a folder for the calendar week, for example `releases/src/2027-w02`, with a `pack.json`:

   ```json
   {
     "id": "2027-w02",
     "version": "1.0.0",
     "title": "Short title",
     "published": "2027-01-11",
     "notes": "One or two sentences for the What's new view."
   }
   ```

2. Put one file per preset next to it. Start from [`templates/`](../templates). Official ids use `weekly.`
   for voices and `space.` for soundspaces. [presets.md](presets.md) explains the format.

3. Match the loudness of every preset, with at least a low and a high speaker:

   ```bash
   cargo run --release -p voxform-cli -- calibrate low.wav high.wav releases/src/2027-w02/0*.json
   ```

4. Listen to each preset, then build the pack. This validates everything, writes
   `releases/packs/2027-w02.json` and lists it in `releases/index.json` with size and SHA-256:

   ```bash
   node scripts/pack.mjs releases/src/2027-w02
   ```

5. Verify, commit all three places and open a pull request:

   ```bash
   node scripts/pack.mjs --check
   ```

The pack is available to everyone as soon as it is on `main`. The app reads
`https://raw.githubusercontent.com/V-Vendetta21/Voxform/main/releases/index.json`.

### Correct a pack

Change the preset, raise its `version` and the `version` in `pack.json`, and build again. The script refuses
new content under an old version, because installed copies could not tell the difference.

### Withdraw a pack

Remove its entry from `releases/index.json`. Copies that people installed keep working. That is
intentional: Voxform never takes a working voice away.

## What the app does with it

- It looks for packs when someone presses **Check now**, or daily if they turned that on. Offline, all
  installed voices keep working.
- Size and checksum must match the index. Every preset must pass the validator. One bad preset refuses the
  whole pack.
- Packs that need a newer engine are shown as incompatible and cannot be installed.
- **What's new** shows names and descriptions before anything is downloaded.

## Community packs

Anyone can share a pack file, and people can import it from **Settings, Packs and updates**. The app checks it
in the same way, marks its presets as **Community**, and does not let them replace included or official
voices. Being importable does not mean that this project reviewed or endorses a pack.

## Releases of the application

1. Set the same version in `Cargo.toml` and `apps/desktop/package.json`, update `CHANGELOG.md`.
2. Go through [manual-test-checklist.md](manual-test-checklist.md) on a real Windows computer.
3. Push a tag such as `v0.2.0`. The release workflow builds the installers, writes checksums and creates a
   **draft** release.
4. Install the files from the draft once more, then publish it. The website shows a download as soon as a
   published release has an installer, and not before.
5. To let the app announce it, set `app.stable` (or `app.preview`) in `releases/index.json` to
   `{ "version": "0.2.0", "url": "https://github.com/V-Vendetta21/Voxform/releases/tag/v0.2.0" }`. The app
   shows a link and never installs updates by itself.
