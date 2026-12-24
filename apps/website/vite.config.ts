import react from '@vitejs/plugin-react';
import { readFileSync } from 'node:fs';
import { defineConfig } from 'vite';

/** The headers of the real host, so that the tests notice when a policy blocks something. */
const { headers } = JSON.parse(readFileSync(new URL('vercel.json', import.meta.url), 'utf8')) as { headers: { headers: { key: string; value: string }[] }[] };

export default defineConfig({
  plugins: [react()],
  build: { target: ['chrome111', 'firefox115', 'safari16.4'], assetsInlineLimit: 0 },
  // The preview server should behave like the host: no wildcard access from other sites.
  preview: { cors: false, headers: Object.fromEntries(headers[0].headers.map((h) => [h.key, h.value])) },
});
