import { defineConfig } from 'vite';
import { mapleAliases } from '../vite-maple-aliases';
export default defineConfig({
  resolve: { alias: mapleAliases },
  root: import.meta.dirname,
  server: { port: 4530, strictPort: true },
});
