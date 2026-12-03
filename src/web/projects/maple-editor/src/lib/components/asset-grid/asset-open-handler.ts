import { InjectionToken, Provider } from '@angular/core';
import type { Asset } from '../../models/asset';

/** Asked when a photo in the grid is opened, before the grid opens it.
 * `true` means the host handled the open; the photo is selected either way. */
export type AssetOpenHandler = (asset: Asset) => boolean;

export const ASSET_OPEN_HANDLER = new InjectionToken<AssetOpenHandler | null>(
  'ASSET_OPEN_HANDLER',
  { providedIn: 'root', factory: () => null },
);

/** `factory` runs in an injection context, so the handler can `inject()`
 * the services it needs. */
export function provideAssetOpenHandler(factory: () => AssetOpenHandler): Provider {
  return { provide: ASSET_OPEN_HANDLER, useFactory: factory };
}
