import { TestBed } from '@angular/core/testing';
import { beforeEach, describe, expect, it } from 'vitest';
import { FsAccessLibrarySource } from '../addressing/fs-access-library-source';
import { LIBRARY_SOURCE } from '../addressing/library-source';
import { LIBRARY_BACKEND } from './library-backend.token';
import { provideHostedWorkspace } from './hosted-workspace.providers';
import { WORKSPACE_CAPABILITIES } from './workspace-capabilities';
import { SERVER_WORKSPACE_PERSISTENCE } from './workspace-persistence';
import { SERVER_LIBRARY_IO } from './server-library-io';

describe('workspace providers', () => {
  beforeEach(() => TestBed.resetTestingModule());

  it('wires Hosted only to browser filesystem services', () => {
    const fsSource = {};
    TestBed.configureTestingModule({
      providers: [provideHostedWorkspace(), { provide: FsAccessLibrarySource, useValue: fsSource }],
    });

    expect(TestBed.inject(LIBRARY_BACKEND)).toBe('hosted');
    expect(TestBed.inject(LIBRARY_SOURCE)).toBe(fsSource);
    expect(TestBed.inject(SERVER_WORKSPACE_PERSISTENCE)).toBeNull();
    expect(TestBed.inject(SERVER_LIBRARY_IO)).toBeNull();
    expect(TestBed.inject(WORKSPACE_CAPABILITIES).resolve('single-file').mode).toBe(
      'hosted-single-file',
    );
  });
});
