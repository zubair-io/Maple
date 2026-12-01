import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import type { Alias } from 'vite';

const webRoot = resolve(import.meta.dirname, '..');

// tsconfig.json opens with block comments, which JSON.parse rejects.
const tsconfig = JSON.parse(
  readFileSync(resolve(webRoot, 'tsconfig.json'), 'utf8').replace(/\/\*[\s\S]*?\*\//g, ''),
) as { compilerOptions: { paths: Record<string, string[]> } };

const escapeForRegExp = (text: string): string => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/**
 * The workspace's path aliases (`@maple-editor`, `@maple-ui`, ...) for a Vite
 * harness, read from `tsconfig.json` so the two cannot drift. Each alias
 * matches its whole specifier: `@maple-ui` must not swallow
 * `@maple-ui/export-modal`.
 */
export const mapleAliases: Alias[] = Object.entries(tsconfig.compilerOptions.paths).map(
  ([specifier, [target]]) => ({
    find: new RegExp(`^${escapeForRegExp(specifier)}$`),
    replacement: resolve(webRoot, target),
  }),
);
