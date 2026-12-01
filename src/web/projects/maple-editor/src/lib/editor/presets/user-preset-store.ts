// user-preset-store.ts — hosted-backend storage for user presets (#1115).
//
// The hosted app (maple-syrup) has no API server, so user presets persist
// in IndexedDB — the same place its thumbnails and folder listings live.
// Self-hosted (maple) stores presets in the API's `presets`
// table instead and never touches this module.
//
// Contract + in-memory variant + IDB variant, mirroring the
// `FolderListingCache` pattern: tests run against the in-memory store
// (jsdom has no IndexedDB); the IndexedDB store is the runtime
// implementation, with documents stored verbatim so unknown fields from
// newer schema versions round-trip untouched (the passthrough rule).

import { openKeyedStore, reqToPromise, txDone } from '@maple-ui/util';
import type { PresetFields } from './preset-model';

/** A stored user-preset document: the canonical preset shape plus the
 *  store-assigned id. Unknown extra keys ride along untouched. */
export interface StoredPreset {
  id: string;
  schemaVersion: number;
  name: string;
  fields: PresetFields;
  [key: string]: unknown;
}

export interface UserPresetStore {
  list(): Promise<StoredPreset[]>;
  put(preset: StoredPreset): Promise<void>;
  delete(id: string): Promise<void>;
}

// ── In-memory variant (tests, non-IDB environments) ───────────────────────

function createInMemoryUserPresetStore(): UserPresetStore {
  const presets = new Map<string, StoredPreset>();
  return {
    list: async () => [...presets.values()].map((p) => structuredClone(p)),
    put: async (preset) => {
      presets.set(preset.id, structuredClone(preset));
    },
    delete: async (id) => {
      presets.delete(id);
    },
  };
}

// ── IndexedDB variant (hosted runtime) ────────────────────────────────────

const DB_NAME = 'maple-presets';
const DB_VERSION = 1;
const STORE = 'presets';

const open = (): Promise<IDBDatabase> => openKeyedStore(DB_NAME, DB_VERSION, STORE, 'id');

async function inTransaction<T>(
  mode: IDBTransactionMode,
  run: (store: IDBObjectStore, tx: IDBTransaction) => Promise<T>,
): Promise<T> {
  const db = await open();
  try {
    const tx = db.transaction(STORE, mode);
    return await run(tx.objectStore(STORE), tx);
  } finally {
    db.close();
  }
}

const IDB_USER_PRESET_STORE: UserPresetStore = {
  list: () =>
    inTransaction('readonly', (store) =>
      reqToPromise(store.getAll() as IDBRequest<StoredPreset[]>),
    ),
  put: (preset) =>
    inTransaction('readwrite', (store, tx) => {
      store.put(preset);
      return txDone(tx);
    }),
  delete: (id) =>
    inTransaction('readwrite', (store, tx) => {
      store.delete(id);
      return txDone(tx);
    }),
};

/** Runtime store for the hosted backend: IDB when the platform has it,
 *  in-memory otherwise (SSR, ancient browsers — presets then last for
 *  the session, which beats a hard failure). */
export function createHostedUserPresetStore(): UserPresetStore {
  return typeof indexedDB === 'undefined' ? createInMemoryUserPresetStore() : IDB_USER_PRESET_STORE;
}
