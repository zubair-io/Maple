// presets.service.ts — develop-preset CRUD + built-ins (#1115, spec §10.7).
//
// One service, two storage backends behind the same surface:
//
//   - a `PRESET_SERVER` port, when a server-backed host provides one;
//   - otherwise IndexedDB via `createHostedUserPresetStore`.
//
// Built-ins come from the bundled `BUILTIN_PRESETS` list (read-only — no
// delete, no overwrite; saving under a built-in name is refused here).
//
// Presets are user DATA, not configuration — nothing here touches the
// settings system, and applying a preset only ever flows through the
// existing adjustment → debounced-XMP-sidecar path (EditorStateService).
// Original image files are never involved.

import { Injectable, computed, inject, signal } from '@angular/core';
import { firstValueFrom } from 'rxjs';

import { PRESET_SERVER, type ServerPresetRow } from './preset-server';
import { BUILTIN_PRESETS, collidesWithBuiltinName } from './builtin-presets';
import {
  PRESET_SCHEMA_VERSION,
  normalizePresetName,
  type Preset,
  type PresetFields,
} from './preset-model';
import { createHostedUserPresetStore, type UserPresetStore } from './user-preset-store';

@Injectable({ providedIn: 'root' })
export class PresetsService {
  private readonly server = inject(PRESET_SERVER);

  /** Browser store; created lazily so a server-backed app never opens the
   *  IndexedDB database at all. */
  private _hostedStore: UserPresetStore | null = null;

  /** Bundled, read-only utility presets. */
  readonly builtins: readonly Preset[] = BUILTIN_PRESETS;

  private readonly _userPresets = signal<readonly Preset[]>([]);
  private readonly _loaded = signal(false);
  private readonly _busy = signal(false);
  private readonly _error = signal<string | null>(null);

  /** User presets, name-sorted (case-insensitive). */
  readonly userPresets = computed(() =>
    [...this._userPresets()].sort((a, b) =>
      a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }),
    ),
  );
  /** True once the first load has completed (success or failure). */
  readonly loaded = computed(() => this._loaded());
  /** True while a load / save / delete is in flight. */
  readonly busy = computed(() => this._busy());
  /** Last operation error, cleared by the next successful operation. */
  readonly error = computed(() => this._error());

  /** (Re)load user presets from the active backend. */
  async load(): Promise<void> {
    this._busy.set(true);
    try {
      if (this.server) {
        const rows = await firstValueFrom(this.server.list());
        this._userPresets.set(rows.map((row) => this._fromApiRow(row)));
      } else {
        const rows = await this.hostedStore().list();
        this._userPresets.set(
          rows.map((row) => ({
            id: row.id,
            schemaVersion: row.schemaVersion,
            name: row.name,
            fields: row.fields,
            builtIn: false,
          })),
        );
      }
      this._error.set(null);
    } catch (err) {
      this._error.set(errorMessage(err, 'Could not load presets'));
    } finally {
      this._loaded.set(true);
      this._busy.set(false);
    }
  }

  /**
   * Save a new user preset from already-captured sparse fields. Returns
   * the created preset, or null on failure (`error()` carries the reason
   * — invalid name, built-in collision, duplicate, backend failure).
   */
  async save(rawName: string, fields: PresetFields): Promise<Preset | null> {
    const name = normalizePresetName(rawName);
    if (!name) {
      this._error.set('Preset names must be 1–120 printable characters.');
      return null;
    }
    if (collidesWithBuiltinName(name)) {
      this._error.set(`"${name}" is a built-in preset name.`);
      return null;
    }
    if (Object.keys(fields).length === 0) {
      this._error.set('No edited settings to save — adjust something first.');
      return null;
    }
    this._busy.set(true);
    try {
      let preset: Preset;
      if (this.server) {
        const row = await firstValueFrom(
          this.server.create({ schemaVersion: PRESET_SCHEMA_VERSION, name, fields }),
        );
        preset = this._fromApiRow(row);
      } else {
        const duplicate = this._userPresets().some(
          (p) => p.name.toLowerCase() === name.toLowerCase(),
        );
        if (duplicate) {
          this._error.set(`A preset named "${name}" already exists.`);
          return null;
        }
        preset = {
          id: crypto.randomUUID(),
          schemaVersion: PRESET_SCHEMA_VERSION,
          name,
          fields,
          builtIn: false,
        };
        await this.hostedStore().put({
          id: preset.id,
          schemaVersion: preset.schemaVersion,
          name: preset.name,
          fields: preset.fields,
        });
      }
      this._userPresets.update((list) => [...list, preset]);
      this._error.set(null);
      return preset;
    } catch (err) {
      this._error.set(errorMessage(err, 'Could not save the preset'));
      return null;
    } finally {
      this._busy.set(false);
    }
  }

  /** Delete a user preset. Built-ins are read-only and refuse to delete. */
  async delete(preset: Preset): Promise<boolean> {
    if (preset.builtIn) {
      this._error.set('Built-in presets cannot be deleted.');
      return false;
    }
    this._busy.set(true);
    try {
      if (this.server) {
        await firstValueFrom(this.server.delete(preset.id));
      } else {
        await this.hostedStore().delete(preset.id);
      }
      this._userPresets.update((list) => list.filter((p) => p.id !== preset.id));
      this._error.set(null);
      return true;
    } catch (err) {
      this._error.set(errorMessage(err, 'Could not delete the preset'));
      return false;
    } finally {
      this._busy.set(false);
    }
  }

  private hostedStore(): UserPresetStore {
    this._hostedStore ??= createHostedUserPresetStore();
    return this._hostedStore;
  }

  private _fromApiRow(row: ServerPresetRow): Preset {
    return {
      id: row.id,
      schemaVersion: row.schemaVersion,
      name: row.name,
      fields: row.fields,
      builtIn: false,
    };
  }
}

function errorMessage(err: unknown, fallback: string): string {
  if (err && typeof err === 'object' && 'error' in err) {
    const inner = (err as { error: unknown }).error;
    if (inner && typeof inner === 'object' && 'error' in inner) {
      const msg = (inner as { error: unknown }).error;
      if (typeof msg === 'string') return msg;
    }
  }
  return fallback;
}
