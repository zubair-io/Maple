// Loaded through a dynamic import, so the profile cache and its hashing stay
// out of the eager bundle of an app that has no lens-profile server.
import type { Injector } from '@angular/core';
import { firstValueFrom } from 'rxjs';
import { cacheLensProfile, lensProfileDigest } from './lens-profile-cache';
import { requireLensProfileServer } from './lens-profile-server';

/** Copy the server's bytes for `reference` into the browser cache, where the
 * worker restores from. */
export async function restoreServerLensProfile(
  injector: Injector,
  reference: string,
): Promise<void> {
  const bytes = await firstValueFrom(
    requireLensProfileServer(injector).download(lensProfileDigest(reference)),
  );
  await cacheLensProfile(
    reference,
    new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes),
  );
}
