import { InjectionToken, Provider, signal } from '@angular/core';
import type { MuiContextMenuEntry } from '@maple-ui';
import type { Asset, AssetId } from '../../models/asset';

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

interface ShownTileMenu {
  readonly asset: Asset;
  readonly x: number;
  readonly y: number;
  readonly entries: readonly MuiContextMenuEntry[];
}

interface TileSelection {
  selectedAssetIds(): ReadonlySet<AssetId>;
  selectAsset(id: AssetId): void;
}

/** The grid's right-click menu on a photo: open at the pointer, run a row,
 * close. A right-click (or a long press, which browsers report the same
 * way) selects the photo first unless it is already in the selection. */
export class AssetTileMenu {
  readonly shown = signal<ShownTileMenu | null>(null);
  private returnFocus: HTMLElement | null = null;

  constructor(
    private readonly menu: AssetContextMenu | null,
    private readonly selection: TileSelection,
  ) {}

  open(asset: Asset, e: MouseEvent): void {
    if (!this.menu) return;
    const entries = this.menu.entries(asset);
    if (entries.length === 0) return;
    e.preventDefault();
    if (!this.selection.selectedAssetIds().has(asset.id)) this.selection.selectAsset(asset.id);
    this.returnFocus = focusTarget(e);
    this.shown.set({ asset, x: e.clientX, y: e.clientY, entries });
  }

  run(id: string): void {
    const shown = this.shown();
    this.close();
    if (shown) this.menu?.run(shown.asset, id);
  }

  // The menu's popover is destroyed rather than detached, so its own focus
  // restore never runs: the right-clicked tile takes focus back here, unless
  // a click outside the menu has already put focus somewhere else.
  close(): void {
    const tile = this.returnFocus;
    this.returnFocus = null;
    const focusInMenuOrLost = focusIsInMenuOrLost();
    this.shown.set(null);
    if (tile?.isConnected && focusInMenuOrLost) tile.focus();
  }
}

function focusIsInMenuOrLost(): boolean {
  const active = document.activeElement;
  return active === null || active === document.body || !!active.closest('.mui-context-menu');
}

function focusTarget(e: MouseEvent): HTMLElement | null {
  const from = (e.target instanceof Element ? e.target : null) ?? e.currentTarget;
  if (!(from instanceof Element)) return null;
  return (
    from.closest<HTMLElement>('button, [role="button"], [tabindex]:not([tabindex="-1"])') ??
    (from instanceof HTMLElement ? from : null)
  );
}
