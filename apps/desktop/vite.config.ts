import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ['**/src-tauri/**'] } },
  build: {
    // WebView2 is evergreen; WebKitGTK 2.44 is the oldest engine the Linux build meets.
    target: ['chrome120', 'safari17'],
    rollupOptions: { input: { main: 'index.html', overlay: 'overlay.html' } },
  },
  test: { environment: 'happy-dom', include: ['tests/**/*.test.tsx'], css: false },
});
