// Asset grid — justified rows of thumbnail cells.
//
// Thumbnail acquisition is delegated to `LibraryStateService.ensureThumbnailUrl`
// (single source of truth for FS-walk / server-asset / .maple-cache /
// decode-fallback paths). The shared `<maple-asset-tile>` component fires
// that loader on mount, so this file only owns layout + selection.

import {
  AfterViewInit,
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  HostListener,
  Injector,
  OnDestroy,
  ViewChild,
  afterRenderEffect,
  computed,
  effect,
  inject,
  input,
  signal,
} from '@angular/core';
import { Router } from '@angular/router';
import { ScrollingModule } from '@angular/cdk/scrolling';
import { RowHeightsVirtualScrollDirective } from './row-heights-virtual-scroll';
import { BrowseReturnPositionService } from './browse-return-position.service';
import { DragDropModule } from '@angular/cdk/drag-drop';
import { LibraryStateService } from '../../state/library-state.service';
import { MapleIconComponent, MuiContextMenuComponent, type MuiContextMenuEntry } from '@maple-ui';
import { Asset, AssetId } from '../../models/asset';
import { GridFolderItem } from '../../models/folder';
import { AssetTileComponent, isSelectCircleClick } from '../asset-tile/asset-tile.component';
import { BatchBarComponent, showsBatchBar } from '../batch-bar/batch-bar.component';
import { FolderTileComponent } from '../folder-tile/folder-tile.component';
import { MuiButtonComponent } from '@maple-ui';
import { MuiEmptyStateComponent } from '@maple-ui';
import type { CullFilter } from '../../state/browse-preferences.service';
import { STORAGE_KEYS, TypedStorage } from '@maple-ui/util';
import { parseAddress } from '../../addressing/maple-address';
import { viewRouteCommands } from '../../addressing/route-address';
import { DRAG_MOVE_CAPABILITY } from '../../workspace/capabilities/drag-move-capability';
import {
  ASSET_GRID_DROP_LIST_ID,
  type AssetDragData,
} from '../../workspace/capabilities/asset-drag-data';
import { TRASH_CAPABILITY } from '../../workspace/capabilities/trash-capability';
import { ASSET_OPEN_HANDLER } from './asset-open-handler';
import { ASSET_CONTEXT_MENU } from './asset-context-menu';

function focusTarget(e: MouseEvent): HTMLElement | null {
  const from = (e.target instanceof Element ? e.target : null) ?? e.currentTarget;
  if (!(from instanceof Element)) return null;
  return (
    from.closest<HTMLElement>('button, [role="button"], [tabindex]:not([tabindex="-1"])') ??
    (from instanceof HTMLElement ? from : null)
  );
}

/** `full` is Maple's toolbar. `compact` fits a one-column grid: sort and
 * filter as icon buttons and the bare count. `hidden` leaves it out. */
export type AssetGridToolbarMode = 'full' | 'compact' | 'hidden';

export type GridItem = { kind: 'folder'; folder: GridFolderItem } | { kind: 'image'; asset: Asset };

/** One rendered grid row. Folder rows hold fixed 180×64 tiles wrapped
 * left-to-right in their own section above the photos (#3099 — the Windows
 * `BrowseFolderTiles` layout); image rows are justified to the container. */
interface GridRow {
  kind: 'folders' | 'images' | 'filter-empty';
  items: GridItem[];
  height: number;
  /** Space between tiles in this row, in px. */
  gap: number;
  /** Space below this row, in px — the last folder row carries the wider
   * section gap that separates the folder block from the photos. */
  spacingBelow: number;
}

/** Folder tile geometry, matching the Windows template (180×64, 4px apart). */
export const FOLDER_TILE_WIDTH = 180;
export const FOLDER_TILE_HEIGHT = 64;
const FOLDER_TILE_GAP = 4;
/** Gap between the folder section and the first photo row. */
const FOLDER_SECTION_GAP = 12;
const IMAGE_GAP = 3;
/** Tall enough for the empty state's icon, title, two-line message and button. */
export const FILTER_EMPTY_ROW_HEIGHT = 220;

const FILTER_EMPTY_SUBJECTS: Record<Exclude<CullFilter, 'all'>, string> = {
  picks: 'picks',
  rejected: 'rejected photos',
  '4stars': '4+ star photos',
  edited: 'edited photos',
};

@Component({
  selector: 'app-asset-grid',
  standalone: true,
  imports: [
    MapleIconComponent,
    MuiButtonComponent,
    MuiContextMenuComponent,
    MuiEmptyStateComponent,
    ScrollingModule,
    RowHeightsVirtualScrollDirective,
    DragDropModule,
    AssetTileComponent,
    FolderTileComponent,
    BatchBarComponent,
  ],
  templateUrl: './asset-grid.component.html',
  styleUrl: './asset-grid.component.scss',
  host: { class: 'flex flex-col min-h-0 flex-1' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class AssetGridComponent implements AfterViewInit, OnDestroy {
  @ViewChild('gridContainer', { read: ElementRef }) gridContainerRef!: ElementRef<HTMLElement>;
  @ViewChild('filterPill', { read: ElementRef }) filterPillRef?: ElementRef<HTMLElement>;

  /** Stable track-by for virtual scroll: keys off the first item's id so row
   * identity survives across re-packs of the same head item. Folder rows and
   * image rows share the same key space (folder ids are 'fs:<path>', asset
   * ids are UUIDs or 'fs:<path>' — disjoint by construction in practice). */
  // Read by the template's `trackBy: trackRow`, which fallow does not parse.
  // fallow-ignore-next-line unused-class-member
  trackRow = (_: number, row: GridRow): string => {
    if (row.kind === 'filter-empty') return 'filter-empty';
    const head = row.items[0];
    if (!head) return `r${_}`;
    return head.kind === 'image' ? head.asset.id : head.folder.id;
  };

  itemKey = (item: GridItem): string => (item.kind === 'image' ? item.asset.id : item.folder.id);

  /** Rendered width of a tile: folders are fixed-width; images scale with
   * their justified row height. */
  itemWidth = (item: GridItem, row: GridRow): number =>
    item.kind === 'folder' ? FOLDER_TILE_WIDTH : item.asset.aspectRatio * row.height;

  readonly toolbar = input<AssetGridToolbarMode>('full');
  /** A host that draws child folders itself (Just Maple's folder covers) turns the folder tiles off. */
  readonly showFolders = input(true);

  readonly state = inject(LibraryStateService);
  private readonly router = inject(Router);
  private readonly openHandler = inject(ASSET_OPEN_HANDLER);
  private readonly contextMenu = inject(ASSET_CONTEXT_MENU);
  /** The host's menu open on a photo, at the pointer. */
  protected readonly tileMenu = signal<{
    asset: Asset;
    x: number;
    y: number;
    entries: readonly MuiContextMenuEntry[];
  } | null>(null);
  private tileMenuReturnFocus: HTMLElement | null = null;
  private readonly injector = inject(Injector);
  protected readonly dragMove = inject(DRAG_MOVE_CAPABILITY);
  private readonly trash = inject(TRASH_CAPABILITY);
  private readonly returnPosition = inject(BrowseReturnPositionService);
  protected readonly assetGridDropListId = ASSET_GRID_DROP_LIST_ID;

  private containerWidth = signal<number>(800);
  private ro?: ResizeObserver;
  private restoreFrame: number | null = null;

  constructor() {
    afterRenderEffect(() => {
      const sourceId = this.state.selectedSourceId();
      const rows = this.gridRows();
      const position = this.returnPosition.forSource(sourceId);
      const grid = this.gridContainerRef?.nativeElement;
      if (!position || !grid) return;
      if (
        !rows.some((row) =>
          row.items.some((item) => item.kind === 'image' && item.asset.id === position.assetId),
        )
      ) {
        if (!this.state.backendLoading()) this.returnPosition.clear();
        return;
      }
      if (this.restoreFrame !== null) return;
      let attempts = 0;
      const restoreWhenMeasured = () => {
        if (this.returnPosition.forSource(this.state.selectedSourceId()) !== position) {
          this.restoreFrame = null;
          return;
        }
        // CDK publishes its scroll height after this render pass. A write before
        // that happens is clamped to zero and loses the saved position.
        if (attempts++ < 20 && position.scrollTop > 0 && grid.scrollHeight <= grid.clientHeight) {
          this.restoreFrame = requestAnimationFrame(restoreWhenMeasured);
          return;
        }
        grid.scrollTop = position.scrollTop;
        this.returnPosition.clear();
        this.restoreFrame = null;
      };
      this.restoreFrame = requestAnimationFrame(restoreWhenMeasured);
    });
  }

  readonly gridRows = computed((): GridRow[] => {
    const folders = this.showFolders() ? this.state.foldersInSelectedFolder() : [];
    const assets = this.state.assetsInSelectedFolder();
    const targetH = this.state.thumbSize();
    const containerW = this.containerWidth();
    const GAP = IMAGE_GAP;

    // Folders first (Finder-style) in their own fixed-tile rows, then the
    // justified image rows.
    const perFolderRow = Math.max(
      1,
      Math.floor((containerW - 6 + FOLDER_TILE_GAP) / (FOLDER_TILE_WIDTH + FOLDER_TILE_GAP)),
    );
    const folderRowCount = Math.ceil(folders.length / perFolderRow);
    const folderRows: GridRow[] = Array.from({ length: folderRowCount }, (_, i) => ({
      kind: 'folders',
      items: folders
        .slice(i * perFolderRow, (i + 1) * perFolderRow)
        .map<GridItem>((f) => ({ kind: 'folder', folder: f })),
      height: FOLDER_TILE_HEIGHT,
      gap: FOLDER_TILE_GAP,
      spacingBelow: i === folderRowCount - 1 ? FOLDER_SECTION_GAP : FOLDER_TILE_GAP,
    }));

    const rows: GridRow[] = [...folderRows];
    let row: GridItem[] = [];
    let rowAr = 0;

    for (const asset of assets) {
      row.push({ kind: 'image', asset });
      rowAr += asset.aspectRatio;
      const rowWidth = rowAr * targetH + (row.length - 1) * GAP;
      if (rowWidth >= containerW * 0.92) {
        const availW = containerW - (row.length - 1) * GAP - 6;
        const h = Math.min(targetH * 1.4, availW / rowAr);
        rows.push({ kind: 'images', items: [...row], height: h, gap: GAP, spacingBelow: GAP });
        row = [];
        rowAr = 0;
      }
    }

    if (row.length) {
      const availW = containerW - (row.length - 1) * GAP - 6;
      const h = Math.min(targetH, availW / rowAr);
      rows.push({
        kind: 'images',
        items: row,
        height: Math.max(h, 40),
        gap: GAP,
        spacingBelow: GAP,
      });
    }

    return this.filterHidesAllPhotos()
      ? [
          ...rows,
          {
            kind: 'filter-empty',
            items: [],
            height: FILTER_EMPTY_ROW_HEIGHT,
            gap: 0,
            spacingBelow: 0,
          },
        ]
      : rows;
  });

  /** Without this a persisted filter that matches nothing reads as a broken
   * or empty folder (#5712). */
  readonly filterHidesAllPhotos = computed(
    () =>
      this.state.assetsInSelectedFolder().length === 0 &&
      this.state.filter() !== 'all' &&
      this.state.searchMatchedAssetsInSelectedFolder().length > 0,
  );

  private readonly searching = computed(() => this.state.searchQuery().trim().length > 0);

  readonly filterEmptyTitle = computed(() => {
    const f = this.state.filter();
    if (f === 'all') return '';
    const subject = FILTER_EMPTY_SUBJECTS[f];
    return this.searching() ? `No ${subject} match this search` : `No ${subject} in this folder`;
  });

  readonly filterEmptyMessage = computed(() => {
    const hidden = this.state.searchMatchedAssetsInSelectedFolder().length;
    const photos = this.searching() ? 'matching photo' : 'photo';
    const subject = hidden === 1 ? `1 ${photos} is` : `${hidden} ${photos}s are`;
    return `${subject} hidden by the ${this.filterLabel()} filter.`;
  });

  /** Each row's full box height (row + spacing below) — what the viewport's
   * row-heights scroll strategy measures against (#3103). */
  readonly rowBoxHeights = computed((): number[] =>
    this.gridRows().map((row) => row.height + row.spacingBelow),
  );

  readonly sortLabel = computed(() => (this.state.sort() === 'date' ? 'Date' : 'Name'));
  readonly sortAriaLabel = computed(() => `Sort: ${this.sortLabel()}`);

  readonly filterEmptyStatus = computed(() =>
    this.filterHidesAllPhotos() ? this.filterEmptyTitle() : '',
  );

  /** While the batch bar shows it owns the "N selected" count (#6433),
   * so the toolbar falls back to the folder's totals. */
  private readonly batchBarShown = computed(() =>
    showsBatchBar(this.state.selectedAssetIds().size, this.state.isSelecting()),
  );

  readonly countLabel = computed(() => {
    const selected = this.state.selectedTotalCount();
    if (selected > 0 && !this.batchBarShown()) return `${selected} selected`;
    const folderCount = this.state.foldersInSelectedFolder().length;
    const photoCount = this.state.assetsInSelectedFolder().length;
    if (folderCount > 0 && photoCount > 0) return `${folderCount} folders · ${photoCount} photos`;
    return folderCount > 0 ? `${folderCount} folders` : `${photoCount} photos`;
  });

  readonly compactCount = computed(() => {
    const selected = this.state.selectedTotalCount();
    if (selected > 0 && !this.batchBarShown()) return selected;
    const photoCount = this.state.assetsInSelectedFolder().length;
    return photoCount > 0 ? photoCount : this.state.foldersInSelectedFolder().length;
  });

  filterLabel = computed(() => {
    const f = this.state.filter();
    if (f === 'picks') return 'Picks';
    if (f === 'rejected') return 'Rejected';
    if (f === '4stars') return '4+ stars';
    if (f === 'edited') return 'Edited';
    return 'All';
  });

  ngAfterViewInit(): void {
    if (!this.gridContainerRef) return;
    const grid = this.gridContainerRef.nativeElement;
    this.ro = new ResizeObserver((entries) => {
      for (const e of entries) this.containerWidth.set(e.contentRect.width);
    });
    this.ro.observe(grid);
    this.containerWidth.set(grid.clientWidth || 800);
    this.scrollToTopOnFolderChange(grid);
  }

  private scrollToTopOnFolderChange(grid: HTMLElement): void {
    let previousSourceId = this.state.selectedSourceId();
    effect(
      () => {
        const sourceId = this.state.selectedSourceId();
        if (sourceId === previousSourceId) return;
        if (this.returnPosition.forSource(previousSourceId)) this.returnPosition.clear();
        previousSourceId = sourceId;
        if (this.returnPosition.forSource(sourceId)) return;
        grid.scrollTop = 0;
      },
      { injector: this.injector },
    );
  }

  ngOnDestroy(): void {
    this.ro?.disconnect();
    if (this.restoreFrame !== null) cancelAnimationFrame(this.restoreFrame);
  }

  // (Thumbnail loading moved to LibraryStateService.ensureThumbnailUrl —
  // asset-grid's `<maple-asset-tile>` and the editor filmstrip's
  // `<maple-asset-thumb>` each fire the loader on mount from their own copy
  // of the same effect. The state service handles the unified address route,
  // absolute paths resolved to that route, server asset ids, the .maple/ disk
  // cache, and the WASM-decode fallback with write-through.)

  // ── Event handlers ────────────────────────────────────────────────────────

  /**
   * Grid click semantics (#2404 — matches Apple's single-tap-opens model):
   * a plain click selects and navigates to `/view/…`; Cmd/Ctrl-click and
   * Shift-click each mutate the selection (toggle / range-extend) and never
   * navigate; while Select mode is on, a click toggles membership (Shift
   * still range-extends — #2976) and never navigates. Double-click-to-open
   * no longer exists — a plain click already navigates, so a second click
   * lands on a torn-down component.
   */
  onThumbClick(asset: Asset, e: MouseEvent): void {
    if (this.startBatchFromCircle(asset, e) || this.selectWithoutOpening(asset, e)) return;
    if (this.openHandler?.(asset)) return;
    this.openInPreview(asset);
  }

  /** The tile's select circle starts a batch with this photo (#6433). */
  private startBatchFromCircle(asset: Asset, e: MouseEvent): boolean {
    if (this.state.isSelecting() || !isSelectCircleClick(e)) return false;
    this.state.toggleSelectMode();
    this.state.selectAsset(asset.id);
    return true;
  }

  /** Applies the click to the selection; true when it should not open the
   * photo (Select mode, Cmd/Ctrl toggle or Shift range). */
  private selectWithoutOpening(asset: Asset, e: MouseEvent): boolean {
    if (this.state.isSelecting()) {
      this.state.selectAsset(asset.id, !e.shiftKey, e.shiftKey);
      return true;
    }
    const additive = e.metaKey || e.ctrlKey;
    const range = e.shiftKey;
    this.state.selectAsset(asset.id, additive, range);
    return additive || range;
  }

  private openInPreview(asset: Asset): void {
    const sourceId = this.state.selectedSourceId();
    if (sourceId) {
      this.returnPosition.remember({
        sourceId,
        assetId: asset.id,
        scrollTop: this.gridContainerRef?.nativeElement.scrollTop ?? 0,
      });
    }

    // Split the slug:relPath id into /view/:slug/** segments — passing the whole
    // id as one segment makes Preview resolve a bogus address and bounce back
    // to Browse.
    void this.router.navigate(viewRouteCommands(asset.id));
  }

  /**
   * A right-click (or a long press, which browsers report the same way) on
   * a photo opens the host's menu at the pointer. The photo becomes the
   * selection first unless it is already part of it, as in Finder.
   */
  onTileContextMenu(asset: Asset, e: MouseEvent): void {
    if (!this.contextMenu) return;
    const entries = this.contextMenu.entries(asset);
    if (entries.length === 0) return;
    e.preventDefault();
    if (!this.state.selectedAssetIds().has(asset.id)) this.state.selectAsset(asset.id);
    this.tileMenuReturnFocus = focusTarget(e);
    this.tileMenu.set({ asset, x: e.clientX, y: e.clientY, entries });
  }

  runTileMenu(id: string): void {
    const menu = this.tileMenu();
    this.closeTileMenu();
    if (menu) this.contextMenu?.run(menu.asset, id);
  }

  // The menu's popover is destroyed rather than detached, so its own focus
  // restore never runs: the right-clicked tile takes focus back here.
  closeTileMenu(): void {
    const tile = this.tileMenuReturnFocus;
    this.tileMenuReturnFocus = null;
    this.tileMenu.set(null);
    tile?.focus();
  }

  /**
   * Folder tiles share the photo tiles' selection gestures (#2976):
   * Cmd/Ctrl-click toggles, Shift-click range-extends across the folder
   * block, and Select mode makes every click a toggle — none of those
   * navigate. Only a plain click outside Select mode drills in.
   */
  onFolderTileClick(folder: GridFolderItem, e: MouseEvent): void {
    if (this.state.isSelecting()) {
      this.state.selectFolder(folder.id, !e.shiftKey, e.shiftKey);
      return;
    }
    const additive = e.metaKey || e.ctrlKey;
    const range = e.shiftKey;
    if (additive || range) {
      this.state.selectFolder(folder.id, additive, range);
      return;
    }

    // Single click drills into the folder — same path the sidebar uses, so
    // selection state, sidebar expansion, and grid contents stay in sync.
    // After M2, folder.id is slug:relPath; derive relPath from it for the first
    // parameter (which openSelfHostedSubfolder now accepts as relPath).
    let relPath = folder.absPath ?? '';
    if (!relPath && folder.id.includes(':')) {
      try {
        relPath = parseAddress(folder.id).relPath;
      } catch {
        /* ignore */
      }
    }
    this.state.openSelfHostedSubfolder(relPath, folder.id);
    this.state.setFolderOpen(folder.id, true);
  }

  /**
   * Delete/Backspace on the grid selection sends it to Trash (#2752) — the
   * same reversible, confirmation-free action the toolbar's "Move to Trash"
   * button calls (`self-hosted-browse-actions.component.ts`), gated on the
   * same `TRASH_CAPABILITY`. Document-scoped like the shortcut handlers in
   * `browse-shell.component.ts` (F2, 1-5, P, X, U) — this component is only
   * mounted while Browse is showing, so there's no separate "grid focused"
   * state to track.
   *
   * Guards, in order: not typing in a text field (matches the existing
   * shortcut handlers' guard), no modal dialog open (batch rename, move-to,
   * metadata editor, the Trash panel's own confirm dialogs — every dialog in
   * this codebase marks its panel `aria-modal="true"`), Trash actually wired
   * up and idle, and a non-empty selection.
   */
  @HostListener('document:keydown', ['$event'])
  // fallow-ignore-next-line complexity
  onGridKeydown(e: KeyboardEvent): void {
    if (e.key !== 'Delete' && e.key !== 'Backspace') return;

    const target = e.target as HTMLElement;
    if (
      target instanceof HTMLInputElement ||
      target instanceof HTMLTextAreaElement ||
      target.isContentEditable
    )
      return;

    if (document.querySelector('[aria-modal="true"]')) return;
    if (!this.trash.available() || this.trash.busy()) return;
    if (this.state.selectedTotalCount() === 0) return;

    const sourceId = this.state.selectedSourceId();
    if (!sourceId) return;

    this.trash.trashAssets([...this.state.selectedAssetIds()], sourceId, [
      ...this.state.selectedFolderIds(),
    ]);
    e.preventDefault();
  }

  // ── Drag-move / drag-copy source (#2644) ───────────────────────────────
  // Only image tiles are draggable — grid-to-folder-tree move/copy is
  // scoped to assets (the ticket title, and the design doc's "Drag assets
  // from the grid"); dragging a grid folder tile is a different, unscoped
  // feature. `dragEnabled` gates whether tiles are draggable at all (NOOP
  // capability → always `false` on Hosted); `dragDataFor` still has to
  // exist unconditionally because `cdkDrag`'s `[cdkDragData]` binding is
  // evaluated regardless of `[cdkDragDisabled]`.
  //
  // Touch-primary devices never get drag: an enabled `cdkDrag` sets
  // `touch-action: none` on its tile, which hijacks a finger swipe as a
  // drag and makes the grid unscrollable on phones and tablets.

  private readonly hasFinePointer =
    typeof matchMedia === 'function' && matchMedia('(pointer: fine)').matches;

  dragEnabled(): boolean {
    return this.hasFinePointer && this.dragMove.available();
  }

  isDraggable(item: GridItem): boolean {
    return item.kind === 'image' && this.dragEnabled();
  }

  /** The current folder every item in the grid lives under — the grid only
   * ever shows one folder's contents, so this is the same for every drag. */
  private currentFolderId(): string {
    return this.state.selectedSourceId();
  }

  dragDataFor(item: GridItem): AssetDragData {
    if (item.kind !== 'image') return { assetIds: [], sourceFolderId: this.currentFolderId() };
    const selected = this.state.selectedAssetIds();
    // Multi-select drag carries the whole selection only when the dragged
    // tile is part of it (design doc) — dragging a tile OUTSIDE the current
    // selection drags just that one tile, leaving the selection untouched.
    const assetIds =
      selected.size > 1 && selected.has(item.asset.id) ? [...selected] : [item.asset.id];
    return { assetIds, sourceFolderId: this.currentFolderId() };
  }

  dragPreviewLabel(item: GridItem): string {
    if (item.kind !== 'image') return '';
    const data = this.dragDataFor(item);
    return data.assetIds.length > 1 ? `${data.assetIds.length} photos` : item.asset.filename;
  }

  onThumbSizeChange(e: Event): void {
    const val = Number((e.target as HTMLInputElement).value);
    this.state.thumbSize.set(val);
    TypedStorage.setRaw(STORAGE_KEYS.THUMB_SIZE, String(val));
  }

  toggleSort(): void {
    const next = this.state.sort() === 'date' ? 'name' : 'date';
    this.state.sort.set(next);
    TypedStorage.set(STORAGE_KEYS.SORT, next);
  }

  cycleFilter(): void {
    const cur = this.state.filter();
    this.applyFilter(
      cur === 'all'
        ? 'picks'
        : cur === 'picks'
          ? 'rejected'
          : cur === 'rejected'
            ? '4stars'
            : cur === '4stars'
              ? 'edited'
              : 'all',
    );
  }

  showAllPhotos(): void {
    this.applyFilter('all');
    // The pressed button's row is removed with the filter, which would drop focus to <body>.
    this.filterPillRef?.nativeElement.querySelector('button')?.focus();
  }

  private applyFilter(next: CullFilter): void {
    this.state.filter.set(next);
    TypedStorage.set(STORAGE_KEYS.FILTER, next);
  }
}
