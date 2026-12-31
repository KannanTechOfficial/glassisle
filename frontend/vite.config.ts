import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';
import type { Plugin } from 'vite';
import { linuxWords, speaks } from './linux-words';

declare const process: { env: Record<string, string | undefined> };

/** Tauri says what it builds for; `--mode linux` does the same without it. */
const forLinux = (mode: string) => mode === 'linux' || (mode !== 'store' && process.env.TAURI_ENV_PLATFORM === 'linux');

const words: Plugin = {
  name: 'linux-words',
  enforce: 'pre',
  transform: (code, id) => (speaks(id) ? { code: linuxWords(code), map: null } : undefined),
};

// The Tauri dev server expects a fixed port and a clear terminal.
export default defineConfig(({ mode }) => ({
  plugins: [forLinux(mode) && words, react(), tailwindcss()],
  // `import.meta.env.MODE` is what the app itself asks.
  define: forLinux(mode) ? { 'import.meta.env.MODE': JSON.stringify('linux') } : {},
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    // CHANGELOG.md lives at the repository root and is bundled into the app.
    fs: { allow: ['..'] },
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    target: 'es2022',
    sourcemap: false,
    cssCodeSplit: false,
    // The app is served from inside the exe, not over a network; the shared
    // chunk (React + motion) is ~440 kB and every page is split out lazily.
    chunkSizeWarningLimit: 500,
  },
}));
