import { defineConfig } from 'vite';
import { mapleAliases } from '../vite-maple-aliases';
import { resolve } from 'node:path';
export default defineConfig({
  resolve: { alias: mapleAliases },
  root: resolve(import.meta.dirname),
  server: {
    port: 4283,
    strictPort: true,
    headers: {
      'Cross-Origin-Opener-Policy': 'same-origin',
      'Cross-Origin-Embedder-Policy': 'require-corp',
    },
    fs: { allow: [resolve(import.meta.dirname, '../..')] },
  },
});
