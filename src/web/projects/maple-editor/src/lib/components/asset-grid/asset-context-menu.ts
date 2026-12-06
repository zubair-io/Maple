import { InjectionToken, Provider } from '@angular/core';
import type { MuiContextMenuEntry } from '@maple-ui';
import type { Asset } from '../../models/asset';

/** A host's right-click menu for a photo in the grid: the rows to show for
 * `asset`, and what a chosen row does. Without one, a right-click on a photo
 * opens the browser's own menu, as before. */
export interface AssetContextMenu {
  entries(asset: Asset): readonly MuiContextMenuEntry[];
  run(asset: Asset, id: string): void;
}

export const ASSET_CONTEXT_MENU = new InjectionToken<AssetContextMenu | null>(
  'ASSET_CONTEXT_MENU',
  { providedIn: 'root', factory: () => null },
);

/** `factory` runs in an injection context, so the menu can `inject()` the
 * services its rows need. */
export function provideAssetContextMenu(factory: () => AssetContextMenu): Provider {
  return { provide: ASSET_CONTEXT_MENU, useFactory: factory };
}
