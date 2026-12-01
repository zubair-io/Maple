// subject-mask-server.spec.ts — the server port helpers (#3300).

import { Injector } from '@angular/core';
import { describe, expect, it } from 'vitest';
import { TestBed } from '@angular/core/testing';
import { of } from 'rxjs';
import {
  SUBJECT_MASK_SERVER,
  type SubjectMaskServer,
  detectServerSubjectMasks,
  fetchServerSubjectMaskRasterBytes,
} from './subject-mask-server';

describe('server subject-mask helpers', () => {
  it('reject when no server is provided', async () => {
    TestBed.configureTestingModule({});
    const injector = TestBed.inject(Injector);
    await expect(detectServerSubjectMasks(injector, 'lib/asset 1')).rejects.toThrow(
      /No subject-mask server/,
    );
    await expect(fetchServerSubjectMaskRasterBytes(injector, '1ebe481c3e3e8053')).rejects.toThrow(
      /No subject-mask server/,
    );
  });

  it('ask the provided server for the people and for the raster bytes', async () => {
    const png = new ArrayBuffer(16);
    const server: SubjectMaskServer = {
      detectPersons: (assetKey) => of({ model: `m/${assetKey}`, persons: [] }),
      fetchRasterBytes: () => of(png),
    };
    TestBed.configureTestingModule({
      providers: [{ provide: SUBJECT_MASK_SERVER, useValue: server }],
    });
    const injector = TestBed.inject(Injector);
    expect((await detectServerSubjectMasks(injector, 'a1')).model).toBe('m/a1');
    expect(await fetchServerSubjectMaskRasterBytes(injector, '1ebe481c3e3e8053')).toBe(png);
  });
});
