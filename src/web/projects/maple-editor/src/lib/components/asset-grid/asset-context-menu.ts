import { InjectionToken, Provider, inject, signal } from '@angular/core';
import type { MuiContextMenuEntry } from '@maple-ui';
import type { Asset, AssetId } from '../../models/asset';
import type { LibraryStateService } from '../../state/library-state.service';
import type { DragMoveCapability } from '../../workspace/capabilities/drag-move-capability';
import { AssetMoveMenu } from './asset-move-menu';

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

/** The grid's tile menu: the host's rows plus Move to, which moves photos
 * out of the folder the grid shows. Runs in an injection context. */
export function tileMenuFor(
  state: LibraryStateService,
  dragMove: DragMoveCapability,
): AssetTileMenu {
  const move = new AssetMoveMenu(dragMove, state.sidebarTree, state.selectedSourceId);
  return new AssetTileMenu(inject(ASSET_CONTEXT_MENU), state, move);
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

/** The grid's right-click menu on a photo: the host's rows, then "Move to ▸"
 * where photos can be moved. Open at the pointer, run a row, close. A
 * right-click (or a long press, which browsers report the same way) selects
 * the photo first unless it is already in the selection, and Move to acts
 * on the whole selection. */
export class AssetTileMenu {
  readonly shown = signal<ShownTileMenu | null>(null);
  private returnFocus: HTMLElement | null = null;

  constructor(
    private readonly menu: AssetContextMenu | null,
    private readonly selection: TileSelection,
    private readonly move: AssetMoveMenu | null = null,
  ) {}

  open(asset: Asset, e: MouseEvent): void {
    // Typing in the tile (renaming it) keeps the browser's own menu with
    // Cut, Copy and Paste, and the rename keeps focus.
    if (inEditableField(e.target)) return;
    const entries = this.entries(asset);
    if (entries.length === 0) return;
    e.preventDefault();
    if (!this.selection.selectedAssetIds().has(asset.id)) this.selection.selectAsset(asset.id);
    this.returnFocus = focusTarget(e);
    this.shown.set({ asset, x: e.clientX, y: e.clientY, entries });
  }

  run(id: string): void {
    const shown = this.shown();
    this.close();
    if (!shown) return;
    const selected = this.selection.selectedAssetIds();
    const assetIds = selected.has(shown.asset.id) ? [...selected] : [shown.asset.id];
    if (this.move?.run(id, assetIds)) return;
    this.menu?.run(shown.asset, id);
  }

  private entries(asset: Asset): MuiContextMenuEntry[] {
    const host = this.menu?.entries(asset) ?? [];
    const move = this.move?.entry();
    if (!move) return [...host];
    return host.length > 0 ? [...host, { divider: true }, move] : [move];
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

function inEditableField(target: EventTarget | null): boolean {
  return (
    target instanceof Element &&
    !!target.closest('input, textarea, select, [contenteditable]:not([contenteditable="false"])')
  );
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
