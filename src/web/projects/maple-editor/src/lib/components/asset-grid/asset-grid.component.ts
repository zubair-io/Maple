// Justified rows of photos. `<maple-rust-grid>` draws and scrolls them, so this
// file owns layout and selection.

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
  viewChild,
} from '@angular/core';
import { Router } from '@angular/router';
import { VIRTUAL_SCROLLABLE } from '@angular/cdk/scrolling';
import { BrowseReturnPositionService } from './browse-return-position.service';
import { DragDropModule } from '@angular/cdk/drag-drop';
import { LibraryStateService } from '../../state/library-state.service';
import { MapleIconComponent, MuiContextMenuComponent } from '@maple-ui';
import { Asset, AssetId } from '../../models/asset';
import { GridFolderItem } from '../../models/folder';
import { AssetTileComponent, isSelectCircleClick } from '../asset-tile/asset-tile.component';
import { BatchBarComponent, showsBatchBar } from '../batch-bar/batch-bar.component';
import { FolderTileComponent } from '../folder-tile/folder-tile.component';
import { MuiButtonComponent } from '@maple-ui';
import { MuiEmptyStateComponent } from '@maple-ui';
import type { CullFilter } from '../../state/browse-preferences.service';
import { STORAGE_KEYS, TypedStorage } from '@maple-ui/util';
import { viewRouteCommands } from '../../addressing/route-address';
import { DRAG_MOVE_CAPABILITY } from '../../workspace/capabilities/drag-move-capability';
import {
  ASSET_GRID_DROP_LIST_ID,
  type AssetDragData,
} from '../../workspace/capabilities/asset-drag-data';
import { TRASH_CAPABILITY } from '../../workspace/capabilities/trash-capability';
import { ASSET_OPEN_HANDLER } from './asset-open-handler';
import { tileMenuFor } from './asset-context-menu';
import { tryParseRelPath } from '../../shells/browse-shell/source-selection';
import { RustGridComponent } from '../rust-grid/rust-grid.component';
import { gridPlan } from '../rust-grid/grid-plan';
import { tileLook } from '../rust-grid/tile-look';
import { FILTER_EMPTY_ROW, FOLDER_TILE_WIDTH, stripRows, type GridRow } from './grid-rows';
import { dayRows } from './day-rows';
import { DayLabelComponent } from './day-label.component';
import { HostedFolderFacts } from '../../state/hosted-folder-facts.service';

/** `full` is Maple's toolbar. `compact` fits a one-column grid: sort and
 * filter as icon buttons and the bare count. `hidden` leaves it out. */
export type AssetGridToolbarMode = 'full' | 'compact' | 'hidden';

/** `strip` is one run of photos with their badges, in the grid's own scroll
 * area. `days` is the Transit 5.4 folder: photos by day with quiet marks,
 * scrolling with whatever `cdkVirtualScrollingElement` holds the grid. */
export type AssetGridArrangement = 'strip' | 'days';

export { FILTER_EMPTY_ROW_HEIGHT, FOLDER_TILE_HEIGHT, FOLDER_TILE_WIDTH } from './grid-rows';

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
    DragDropModule,
    AssetTileComponent,
    FolderTileComponent,
    BatchBarComponent,
    RustGridComponent,
    DayLabelComponent,
  ],
  templateUrl: './asset-grid.component.html',
  host: { class: 'flex flex-col min-h-0 flex-1' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class AssetGridComponent implements AfterViewInit, OnDestroy {
  @ViewChild('gridContainer', { read: ElementRef }) gridContainerRef!: ElementRef<HTMLElement>;
  @ViewChild('filterPill', { read: ElementRef }) filterPillRef?: ElementRef<HTMLElement>;

  private readonly rustGrid = viewChild(RustGridComponent);

  readonly toolbar = input<AssetGridToolbarMode>('full');
  readonly arrangement = input<AssetGridArrangement>('strip');
  /** A host that draws child folders itself (Just Maple's folder covers) turns the folder tiles off. */
  readonly showFolders = input(true);

  readonly state = inject(LibraryStateService);
  private readonly router = inject(Router);
  private readonly openHandler = inject(ASSET_OPEN_HANDLER);
  private readonly injector = inject(Injector);
  protected readonly dragMove = inject(DRAG_MOVE_CAPABILITY);
  readonly tileMenu = tileMenuFor(this.state, this.dragMove);
  private readonly trash = inject(TRASH_CAPABILITY);
  private readonly returnPosition = inject(BrowseReturnPositionService);
  protected readonly assetGridDropListId = ASSET_GRID_DROP_LIST_ID;

  private readonly facts = inject(HostedFolderFacts);
  protected readonly outerScroller = inject(VIRTUAL_SCROLLABLE, {
    optional: true,
  })?.getElementRef().nativeElement;

  private containerWidth = signal<number>(800);
  private ro?: ResizeObserver;
  private restoreFrame: number | null = null;

  constructor() {
    afterRenderEffect(() => {
      const sourceId = this.state.selectedSourceId();
      const rows = this.gridRows();
      const position = this.returnPosition.forSource(sourceId);
      const grid = this.scroller();
      if (!position || !grid || !this.rustGrid()?.ready()) return;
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
        // The grid takes its height after this render pass. A write before that
        // happens is clamped to zero and loses the saved position.
        if (attempts++ < 20 && position.scrollTop > 0 && grid.scrollHeight <= grid.clientHeight) {
          this.restoreFrame = requestAnimationFrame(restoreWhenMeasured);
          return;
        }
        const top = this.rustGrid()?.topOf(position.assetId);
        grid.scrollTop =
          top === undefined || position.photoTop === undefined
            ? position.scrollTop
            : top - position.photoTop;
        this.returnPosition.clear();
        this.restoreFrame = null;
      };
      this.restoreFrame = requestAnimationFrame(restoreWhenMeasured);
    });
  }

  readonly gridRows = computed((): GridRow[] => {
    const folders = this.showFolders() ? this.state.foldersInSelectedFolder() : [];
    const assets = this.state.assetsInSelectedFolder();
    const [width, thumbSize] = [this.containerWidth(), this.state.thumbSize()];
    const rows =
      this.arrangement() === 'days'
        ? dayRows(folders, assets, width, thumbSize, this.byDay())
        : stripRows(folders, assets, width, thumbSize);
    return this.filterHidesAllPhotos() ? [...rows, FILTER_EMPTY_ROW] : rows;
  });

  private readonly byDay = computed(
    () => this.state.sort() === 'date' && this.facts.datesKnown(this.state.selectedSourceId()),
  );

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

  readonly plan = computed(() =>
    gridPlan(this.gridRows(), (item, row) =>
      item.kind === 'folder'
        ? (row.tileWidth ?? FOLDER_TILE_WIDTH)
        : item.asset.aspectRatio * row.height,
    ),
  );

  readonly looks = computed((): readonly number[] => {
    const isQuiet = this.arrangement() === 'days';
    const selected = this.state.selectedAssetIds();
    const isBatch = isQuiet && showsBatchBar(selected.size, this.state.isSelecting());
    return this.plan().photos.map((asset) =>
      tileLook({
        isFaint: !!asset.hidden || (isQuiet && asset.flag === 'reject'),
        isFramed: isBatch && selected.has(asset.id),
      }),
    );
  });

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
    this.scrollToTopOnFolderChange(this.scroller() ?? grid);
  }

  /** The element that scrolls the photos: the grid's own, or the one a host
   * put around it. */
  private scroller(): HTMLElement | undefined {
    return this.outerScroller ?? this.gridContainerRef?.nativeElement;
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
  onThumbClick(asset: Asset, e: MouseEvent | KeyboardEvent): void {
    if (this.startBatchFromCircle(asset, e) || this.selectWithoutOpening(asset, e)) return;
    if (this.openHandler?.(asset)) return;
    this.openInPreview(asset);
  }

  /** Keys like P and 1 to 5 act on the photo the arrows went to. Select mode
   * keeps what is checked. */
  onPhotoFocused(asset: Asset): void {
    if (this.state.isSelecting()) this.state.focusedAssetId.set(asset.id);
    else this.state.selectAsset(asset.id);
  }

  /** The tile's select circle starts a batch with this photo (#6433). */
  private startBatchFromCircle(asset: Asset, e: MouseEvent | KeyboardEvent): boolean {
    if (this.state.isSelecting() || !isSelectCircleClick(e)) return false;
    this.state.toggleSelectMode();
    this.state.selectAsset(asset.id);
    return true;
  }

  /** Applies the click to the selection; true when it should not open the
   * photo (Select mode, Cmd/Ctrl toggle or Shift range). */
  private selectWithoutOpening(asset: Asset, e: MouseEvent | KeyboardEvent): boolean {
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
      const scrollTop = this.scroller()?.scrollTop ?? 0;
      const top = this.rustGrid()?.topOf(asset.id);
      this.returnPosition.remember({
        sourceId,
        assetId: asset.id,
        scrollTop,
        photoTop: top === undefined ? undefined : top - scrollTop,
      });
    }

    // Split the slug:relPath id into /view/:slug/** segments — passing the whole
    // id as one segment makes Preview resolve a bogus address and bounce back
    // to Browse.
    void this.router.navigate(viewRouteCommands(asset.id));
  }

  /**
   * Folder tiles share the photo tiles' selection gestures (#2976):
   * Cmd/Ctrl-click toggles, Shift-click range-extends across the folder
   * block, and Select mode makes every click a toggle — none of those
   * navigate. Only a plain click outside Select mode drills in.
   */
  onFolderTileClick(folder: GridFolderItem, e: MouseEvent | KeyboardEvent): void {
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

    this.drillInto(folder);
  }

  /** A plain click drills in by the sidebar's path; folder.id is slug:relPath since M2. */
  private drillInto(folder: GridFolderItem): void {
    if (this.state.backend === 'hosted' && this.state.activateHostedFolder(folder.id))
      return this.state.setFolderOpen(this.state.selectedSourceId(), true);
    const relPath = folder.absPath || (folder.id.includes(':') ? tryParseRelPath(folder.id) : '');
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
  // Only image tiles are draggable: grid-to-folder-tree move/copy is scoped
  // to assets. `dragEnabled` gates dragging at all (always `false` on Hosted);
  // `dragDataFor` must exist anyway, since `[cdkDragData]` is evaluated
  // regardless of `[cdkDragDisabled]`. Touch-primary devices never get drag:
  // an enabled `cdkDrag` sets `touch-action: none`, which turns a finger
  // swipe into a drag and makes the grid unscrollable on phones and tablets.

  private readonly hasFinePointer =
    typeof matchMedia === 'function' && matchMedia('(pointer: fine)').matches;

  dragEnabled(): boolean {
    return this.hasFinePointer && this.dragMove.available();
  }

  /** The current folder every item in the grid lives under — the grid only
   * ever shows one folder's contents, so this is the same for every drag. */
  private currentFolderId(): string {
    return this.state.selectedSourceId();
  }

  dragDataFor(asset: Asset): AssetDragData {
    const selected = this.state.selectedAssetIds();
    // Multi-select drag carries the whole selection only when the dragged
    // tile is part of it (design doc) — dragging a tile OUTSIDE the current
    // selection drags just that one tile, leaving the selection untouched.
    const assetIds = selected.size > 1 && selected.has(asset.id) ? [...selected] : [asset.id];
    return { assetIds, sourceFolderId: this.currentFolderId() };
  }

  dragPreviewLabel(asset: Asset): string {
    const data = this.dragDataFor(asset);
    return data.assetIds.length > 1 ? `${data.assetIds.length} photos` : asset.filename;
  }

  onThumbSizeChange(e: Event): void {
    this.state.setThumbSize(Number((e.target as HTMLInputElement).value));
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
