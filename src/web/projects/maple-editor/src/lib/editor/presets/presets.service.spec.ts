// presets.service.spec.ts — PresetsService CRUD over both backends
// (#1115, spec §10.7).
//
// Server-backed: the `PRESET_SERVER` port, answered by an in-test server.
// Hosted: the user-preset store — jsdom has no IndexedDB, so
// `createHostedUserPresetStore` hands back the in-memory variant; the
// service behavior under test is identical either way.

import { type Mock, beforeEach, describe, expect, it, vi } from 'vitest';
import { TestBed } from '@angular/core/testing';
import { of, throwError } from 'rxjs';

import { BUILTIN_PRESETS } from './builtin-presets';
import type { Preset } from './preset-model';
import { PRESET_SERVER, type PresetServer, type ServerPresetRow } from './preset-server';
import { PresetsService } from './presets.service';

function wireRow(
  id: string,
  name: string,
  fields: Record<string, number | string>,
): ServerPresetRow {
  return {
    id,
    schemaVersion: 1,
    name,
    fields,
    createdAt: '2026-06-10T00:00:00Z',
    updatedAt: '2026-06-10T00:00:00Z',
  };
}

/** The error shape a server's JSON `{ error }` body arrives in. */
const serverError = (message: string) => throwError(() => ({ error: { error: message } }));

describe('PresetsService (server-backed)', () => {
  let svc: PresetsService;
  let server: Record<keyof PresetServer, Mock>;

  beforeEach(() => {
    server = {
      list: vi.fn(() => of([])),
      create: vi.fn(),
      delete: vi.fn(() => of({ ok: true })),
    };
    TestBed.configureTestingModule({
      providers: [{ provide: PRESET_SERVER, useValue: server }],
    });
    svc = TestBed.inject(PresetsService);
  });

  it('exposes the bundled built-ins without any backend call', () => {
    expect(svc.builtins).toBe(BUILTIN_PRESETS);
    expect(svc.builtins.length).toBeGreaterThan(0);
    expect(svc.builtins.every((p) => p.builtIn)).toBe(true);
    expect(server.list).not.toHaveBeenCalled();
  });

  it('load() lists the server presets and sorts case-insensitively', async () => {
    server.list.mockReturnValue(
      of([wireRow('a1', 'zebra', { contrast: 1 }), wireRow('b2', 'Alpha', { exposure: 1 })]),
    );
    await svc.load();
    expect(svc.loaded()).toBe(true);
    expect(svc.error()).toBeNull();
    expect(svc.userPresets().map((x) => x.name)).toEqual(['Alpha', 'zebra']);
    expect(svc.userPresets().every((x) => !x.builtIn)).toBe(true);
  });

  it('load() surfaces a failure on error() and still flips loaded()', async () => {
    server.list.mockReturnValue(serverError('boom'));
    await svc.load();
    expect(svc.loaded()).toBe(true);
    expect(svc.error()).toBe('boom');
    expect(svc.userPresets()).toEqual([]);
  });

  it('save() sends the sparse document and appends the created preset', async () => {
    server.create.mockReturnValue(of(wireRow('c3', 'My Sunset', { contrast: -25 })));
    const created = await svc.save('  My Sunset  ', { contrast: -25 });
    expect(server.create).toHaveBeenCalledWith({
      schemaVersion: 1,
      name: 'My Sunset',
      fields: { contrast: -25 },
    });
    expect(created).not.toBeNull();
    expect(created!.id).toBe('c3');
    expect(svc.userPresets().map((x) => x.name)).toEqual(['My Sunset']);
    expect(svc.error()).toBeNull();
  });

  it('save() surfaces the server duplicate message and returns null', async () => {
    server.create.mockReturnValue(serverError('a preset named "Dupe" already exists'));
    expect(await svc.save('Dupe', { contrast: 1 })).toBeNull();
    expect(svc.error()).toBe('a preset named "Dupe" already exists');
  });

  it('save() refuses invalid names, built-in collisions, and empty fields locally', async () => {
    expect(await svc.save('   ', { contrast: 1 })).toBeNull();
    expect(svc.error()).toContain('Preset names');

    expect(await svc.save('monochrome', { contrast: 1 })).toBeNull();
    expect(svc.error()).toContain('built-in');

    expect(await svc.save('Fine Name', {})).toBeNull();
    expect(svc.error()).toContain('No edited settings');
    expect(server.create).not.toHaveBeenCalled();
  });

  it('delete() deletes by id and drops the row; built-ins refuse', async () => {
    server.list.mockReturnValue(of([wireRow('d4', 'Doomed', { exposure: 1 })]));
    await svc.load();

    expect(await svc.delete(svc.userPresets()[0])).toBe(true);
    expect(server.delete).toHaveBeenCalledWith('d4');
    expect(svc.userPresets()).toEqual([]);

    expect(await svc.delete(BUILTIN_PRESETS[0])).toBe(false);
    expect(svc.error()).toContain('Built-in');
    expect(server.delete).toHaveBeenCalledTimes(1);
  });
});

describe('PresetsService (hosted backend, in-memory store)', () => {
  let svc: PresetsService;

  beforeEach(() => {
    TestBed.configureTestingModule({});
    svc = TestBed.inject(PresetsService);
  });

  it('saves, lists, and deletes through the store, with no server', async () => {
    await svc.load();
    expect(svc.loaded()).toBe(true);
    expect(svc.userPresets()).toEqual([]);

    const created = await svc.save('Beta', { contrast: 5 });
    expect(created).not.toBeNull();
    await svc.save('alpha', { exposure: 0.5 });
    expect(svc.userPresets().map((x) => x.name)).toEqual(['alpha', 'Beta']);

    // The store (not just the signal) holds the rows: a re-load round-trips.
    await svc.load();
    expect(svc.userPresets().map((x) => x.name)).toEqual(['alpha', 'Beta']);

    expect(await svc.delete(created as Preset)).toBe(true);
    await svc.load();
    expect(svc.userPresets().map((x) => x.name)).toEqual(['alpha']);
  });

  it('rejects duplicate names case-insensitively', async () => {
    await svc.load();
    await svc.save('Golden Hour', { contrast: 5 });
    expect(await svc.save('golden hour', { contrast: 9 })).toBeNull();
    expect(svc.error()).toContain('already exists');
  });
});
