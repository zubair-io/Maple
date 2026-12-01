import { defineConfig } from 'vite';
import { mapleAliases } from '../vite-maple-aliases';
import { resolve } from 'node:path';
import { rawWasmAssetsPlugin } from '../vite-raw-wasm-assets';

const pkgDirectory = resolve(
  import.meta.dirname,
  '../../projects/maple-common/src/lib/raw-pipeline/pkg',
);

export default defineConfig({
  resolve: { alias: mapleAliases },
  root: resolve(import.meta.dirname),
  optimizeDeps: { entries: ['main.ts', 'hosted-raw-cache-test.ts'] },
  publicDir: resolve(import.meta.dirname, '../../../../resources'),
  plugins: [rawWasmAssetsPlugin(pkgDirectory)],
  server: {
    port: 4281,
    strictPort: true,
    headers: {
      'Cross-Origin-Opener-Policy': 'same-origin',
      'Cross-Origin-Embedder-Policy': 'require-corp',
    },
    fs: { allow: [resolve(import.meta.dirname, '../..')] },
  },
});
