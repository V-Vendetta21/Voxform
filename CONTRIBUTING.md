# Contributing

Thank you for helping. Small fixes can go straight into a pull request. For larger changes, open an issue
first so that nobody works in vain. The [code of conduct](CODE_OF_CONDUCT.md) applies everywhere.

## A voice or soundspace

1. Read [docs/presets.md](docs/presets.md), and start from [`templates/`](templates) or from an export of
   Voice Lab.
2. Check the file:

   ```bash
   node packages/preset-schema/lint.mjs my-voice.json
   ```

3. Open a pull request that adds it to `contrib/`. Say how it should sound and which kinds of voices you
   tried it with. Do not attach recordings of other people.

Accepted presets go into one of the next weekly packs with your name in `author`.

**Rules for presets**

- Your own work, released as CC0-1.0.
- Fictional or descriptive. Nothing that imitates, names or hints at a real person, a performer, or a
  character that belongs to somebody else.
- Data only. No links to downloads, no samples.
- Understandable speech, unless being broken is the point.

## Code

You need Rust (stable), Node 22 or later, and on Linux the packages named in the
[README](README.md#build-from-source).

```bash
npm install
```

```bash
npm run app
```

Before a pull request:

```bash
cargo fmt --all && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
npm run check && npm test
```

On Linux, the live audio test runs on a private sound server and does not touch your own audio:

```bash
scripts/pulse-test.sh
```

**What reviewers look at**

- The audio thread does not allocate, lock, wait or log. `engine/dsp/tests/realtime.rs` checks the first.
- Nothing stores or sends microphone audio. There are no exceptions, not even for debugging.
- Controls do what they say. No placeholders, no invented numbers.
- New parameters go into the stage tables in `engine/dsp/src/stages`. Regenerate what depends on them:

  ```bash
  cargo build -p voxform-cli && target/debug/voxform spec > packages/preset-schema/stages.json && target/debug/voxform spec --schema > packages/preset-schema/preset.schema.json && node packages/preset-schema/docs.mjs
  ```

- New dependencies need a permissive licence and a reason. Update the list:

  ```bash
  node scripts/notices.mjs
  ```

- Interface text is short and plain. Everything works with a keyboard.

[docs/architecture.md](docs/architecture.md) shows where things are.

## Reporting a problem

Use the issue form. For sound problems, the text from **Settings, About, Copy diagnostics** helps a lot. It
holds device names, sample rates and measurements, never audio. Report security problems
[privately](SECURITY.md).
