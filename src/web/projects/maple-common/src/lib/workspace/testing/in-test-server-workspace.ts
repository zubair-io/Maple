import { EnvironmentProviders, makeEnvironmentProviders } from '@angular/core';
import { NEVER, type Observable } from 'rxjs';
import { LIBRARY_SOURCE, type LibrarySource } from '../../addressing/library-source';
import { LIBRARY_BACKEND } from '../library-backend.token';
import { SERVER_LIBRARY_IO, type ServerLibraryIo } from '../server-library-io';
import { SELF_HOSTED_WORKSPACE_POLICY, WORKSPACE_CAPABILITIES } from '../workspace-capabilities';
import { WORKFLOW_VARIANT_SERVER, type WorkflowVariantServer } from '../workflow-variant-server';
import {
  SERVER_WORKSPACE_PERSISTENCE,
  type ServerWorkspacePersistence,
} from '../workspace-persistence';

/** What a spec's server stand-in may answer. Anything it leaves out behaves
 * like a request the server never answers. */
export type InTestServer = Partial<ServerLibraryIo> & {
  getXmp?: (path: string) => Observable<string | null>;
  putXmp?: (path: string, xml: string) => Observable<unknown>;
  putPreview?: (path: string, bytes: Blob, contentType: string) => Observable<unknown>;
};

const pending = <T>(): Promise<T> => new Promise<T>(() => undefined);

const UNANSWERED_LIBRARY_SOURCE: LibrarySource = {
  listFolder: () => pending(),
  imageBlob: () => pending(),
  thumbBlob: () => pending(),
  previewBlob: () => pending(),
};

const UNANSWERED_VARIANT_SERVER: WorkflowVariantServer = {
  list: () => NEVER,
  create: () => NEVER,
};

function persistenceOver(server: InTestServer): ServerWorkspacePersistence {
  return {
    readSidecar: (path) => server.getXmp?.(path) ?? NEVER,
    writeSidecar: (path, xml) => (server.putXmp?.(path, xml) ?? NEVER) as Observable<string>,
    restoreSidecar: () => NEVER,
    snapshotSidecar: () => NEVER,
    commitSidecar: () => NEVER,
    writePreview: (path, bytes, contentType) =>
      (server.putPreview?.(path, bytes, contentType) ?? NEVER) as Observable<void>,
  };
}

/**
 * The ports a server-backed host provides, answered by a spec's stand-in
 * server, so shared library and editor code can be exercised in its
 * server-backed mode without an HTTP client.
 */
export function provideInTestServerWorkspace(server: InTestServer = {}): EnvironmentProviders {
  return makeEnvironmentProviders([
    { provide: LIBRARY_BACKEND, useValue: 'self-hosted' },
    { provide: LIBRARY_SOURCE, useValue: UNANSWERED_LIBRARY_SOURCE },
    { provide: WORKSPACE_CAPABILITIES, useValue: SELF_HOSTED_WORKSPACE_POLICY },
    { provide: SERVER_WORKSPACE_PERSISTENCE, useValue: persistenceOver(server) },
    { provide: WORKFLOW_VARIANT_SERVER, useValue: UNANSWERED_VARIANT_SERVER },
    { provide: SERVER_LIBRARY_IO, useValue: server },
  ]);
}
