import { STORAGE_KEYS, TypedStorage } from '@maple-ui/util';

const QUERY_PARAM = 'rustGrid';

/** Remembers `?rustGrid=1` (on) or `?rustGrid=0` (off) from the address the
 * app was opened at. Hosts call it once at startup, before the router drops
 * the query. */
export function rememberRustGridChoice(search = globalThis.location?.search ?? ''): void {
  const asked = new URLSearchParams(search).get(QUERY_PARAM);
  if (asked === '1' || asked === '0') TypedStorage.set(STORAGE_KEYS.RUST_GRID, asked === '1');
}

/** Whether Browse draws the Rust grid (#6598, experimental, off by default). */
export function rustGridEnabled(): boolean {
  return TypedStorage.get<boolean>(STORAGE_KEYS.RUST_GRID) === true;
}
