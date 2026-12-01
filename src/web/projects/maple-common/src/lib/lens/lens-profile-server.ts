// The server half of imported lens profiles (#3479): upload the exact file,
// and download the exact bytes for a digest. A server-backed host provides
// `LENS_PROFILE_SERVER`; without one the token is `null`. Callers hold an
// `Injector` because the render pipeline service that needs the restore is
// itself provided in root.
import { InjectionToken, type Injector } from '@angular/core';
import { firstValueFrom, type Observable } from 'rxjs';
import type { LensProfileInventory } from './lens-profile.types';

export interface LensProfileServer {
  upload(file: File): Observable<LensProfileInventory>;
  download(digest: string): Observable<ArrayBuffer>;
}

export const LENS_PROFILE_SERVER = new InjectionToken<LensProfileServer | null>(
  'LENS_PROFILE_SERVER',
  { providedIn: 'root', factory: () => null },
);

export function requireLensProfileServer(injector: Injector): LensProfileServer {
  const server = injector.get(LENS_PROFILE_SERVER);
  if (server === null) throw new Error('No lens-profile server is available.');
  return server;
}

/** Upload the exact file; resolves with the server's content reference. */
export async function uploadServerLensProfile(injector: Injector, file: File): Promise<string> {
  return (await firstValueFrom(requireLensProfileServer(injector).upload(file))).reference;
}
