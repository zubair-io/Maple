# maple-ui

The Maple UI design system for the web: the `mui-*` components, the icon set, the design tokens and motion values, the layout service, and a few dependency-free helpers.

It imports nothing from `maple-editor` or `maple-syrup`; `tools/check_web_layers.py` holds that. Other projects import it by its alias:

```ts
import { MuiButtonComponent } from '@maple-ui';
```

The helpers in `src/lib/util/` are exported from `@maple-ui/util` (`src/util.ts`) and not from `@maple-ui`, so a service, a Web Worker or a test harness can import them without loading a component.

A component that a consumer uses inside an `@defer` block needs an entry point of its own, because the deferred load imports the module the component came from. `@maple-ui/export-modal` (`src/export-modal.ts`) is the one that exists today.

The token files under `src/lib/generated/` are written by `tools/codegen.sh` from `raw-core`; do not edit them by hand.

```bash
bun x ng test maple-ui
```
