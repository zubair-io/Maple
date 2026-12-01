import { InjectionToken } from '@angular/core';
import type { Observable } from 'rxjs';
import type { PresetFields } from './preset-model';

/** A user preset as a server stores it. The server assigns the id. */
export interface ServerPresetRow {
  id: string;
  schemaVersion: number;
  name: string;
  fields: PresetFields;
  [key: string]: unknown;
}

/**
 * User presets kept on a server. A server-backed host provides it; without
 * one the token is `null` and presets live in the browser's IndexedDB. The
 * server decides what counts as a duplicate name and reports it as an error.
 */
export interface PresetServer {
  list(): Observable<ServerPresetRow[]>;
  create(preset: {
    schemaVersion: number;
    name: string;
    fields: PresetFields;
  }): Observable<ServerPresetRow>;
  delete(id: string): Observable<unknown>;
}

export const PRESET_SERVER = new InjectionToken<PresetServer | null>('PRESET_SERVER', {
  providedIn: 'root',
  factory: () => null,
});
