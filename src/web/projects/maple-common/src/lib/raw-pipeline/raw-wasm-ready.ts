import init, { install_panic_hook } from './pkg/raw_wasm';
import { RAW_WASM_URL } from './wasm-asset-url';

let readyPromise: Promise<void> | null = null;

export function ensureRawWasmReady(): Promise<void> {
  if (!readyPromise) {
    readyPromise = init({ module_or_path: RAW_WASM_URL }).then(() => {
      // Surface Rust panics in DevTools instead of opaque WASM traps.
      try {
        install_panic_hook();
      } catch {
        // Older pkg without the export — non-fatal.
      }
    });
  }
  return readyPromise;
}
