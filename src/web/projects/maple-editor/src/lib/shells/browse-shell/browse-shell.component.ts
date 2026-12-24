import { RecipeExportDialogComponent } from '../../export/recipe-export-dialog/recipe-export-dialog.component';
// BrowseShell — 3-column layout + window chrome + keyboard handling.
// Ported from _design-reference/app.jsx (WindowChrome + App layout).
// P7: window.location.href navigation replaced by Router.

import {
  ChangeDetectionStrategy,
  Component,
  HostListener,
  Injector,
  computed,
  effect,
  inject,
  input,
  output,
  signal,
} from '@angular/core';
import { takeUntilDestroyed } from '@angular/core/rxjs-interop';
import { ActivatedRoute, Router } from '@angular/router';
import { CdkDropListGroup } from '@angular/cdk/drag-drop';
import { LibraryStateService } from '../../state/library-state.service';
import { LAST_SOURCE_KEY } from '../../state/library-fetch.service';
import { TypedStorage } from '@maple-ui/util';
import { parseAddress, formatAddress } from '../../addressing/maple-address';
import {
  routeSegmentsToAddress,
  addressToRouteSegments,
  viewRouteCommands,
} from '../../addressing/route-address';
import { LayoutService } from '@maple-ui';
import { FolderTreeComponent } from '../../components/folder-tree/folder-tree.component';
import { SourcePickerDrawerComponent } from '../source-picker-drawer/source-picker-drawer.component';
import { ToolbarActionsComponent } from './toolbar-actions/toolbar-actions.component';
import { ToolbarRoomDirective } from './toolbar-actions/toolbar-room.directive';
import { AssetGridComponent } from '../../components/asset-grid/asset-grid.component';
import { ASSET_OPEN_HANDLER } from '../../components/asset-grid/asset-open-handler';
import { FolderScreenComponent } from '../../components/folder-screen/folder-screen.component';
import type { FolderAction } from '../../components/folder-screen/folder-more-menu';
import { rustGridEnabled } from '../../components/rust-grid/rust-grid.pref';
import { BROWSE_SCREEN } from './browse-screen';
import { DropZoneComponent } from '../../components/drop-zone/drop-zone.component';
import { MuiButtonComponent } from '@maple-ui';
import { PasteSettingsDialogComponent } from '../../editor/copy-paste/paste-settings-dialog.component';
import { AdjustmentClipboardService } from '../../editor/copy-paste/adjustment-clipboard.service';
import { BatchSyncService } from '../../editor/copy-paste/batch-sync.service';
import { BatchSyncBannerComponent } from '../../editor/copy-paste/batch-sync-banner.component';
import type {
  AdjustmentTransferRequest,
  WhiteBalanceBaseline,
} from '../../editor/copy-paste/adjustment-transfer';
import type { AdjustmentGroupId } from '../../editor/copy-paste/adjustment-groups';
import { selectSidebarEntry } from './source-selection';
import type { AssetId } from '../../models/asset';
import type { AdjustmentModel } from '../../models/adjustment-model';
// Interface, not the concrete AssetRenameService — see
// asset-rename-capability.ts's module doc (keeps BunApiBackendService out
// of Hosted's static bundle; BrowseShellComponent is shared by both apps).
import { ASSET_RENAME_CAPABILITY } from '../../workspace/capabilities/asset-rename-capability';
// Same reasoning for drag-move (#2644) — see drag-move-capability.ts's
// module doc. Mounted here (not inside `FolderTreeComponent`) so the
// collision prompt / completion summary stay reachable on phone, where the
// inline sidebar (and the `FolderTreeComponent` instance inside it) is torn
// down whenever the source-picker drawer is closed.
import {
  DRAG_MOVE_CAPABILITY,
  type DragMoveCollisionPolicy,
} from '../../workspace/capabilities/drag-move-capability';
import { DragMoveCollisionDialogComponent } from '../../components/drag-move/drag-move-collision-dialog.component';
import { DragMoveSummaryBannerComponent } from '../../components/drag-move/drag-move-summary-banner.component';

@Component({
  selector: 'browse-shell',
  standalone: true,
  imports: [
    FolderScreenComponent,
    FolderTreeComponent,
    AssetGridComponent,
    DropZoneComponent,
    MuiButtonComponent,
    PasteSettingsDialogComponent,
    SourcePickerDrawerComponent,
    ToolbarActionsComponent,
    ToolbarRoomDirective,
    RecipeExportDialogComponent,
    DragMoveCollisionDialogComponent,
    DragMoveSummaryBannerComponent,
    BatchSyncBannerComponent,
    CdkDropListGroup,
  ],
  templateUrl: './browse-shell.component.html',
  host: { class: 'flex w-screen h-screen box-border bg-bg' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class BrowseShellComponent {
  readonly exportRecipesVisible = signal(false);
  readonly exportAssets = computed(() =>
    this.state.assets().filter((asset) => this.state.selectedAssetIds().has(asset.id)),
  );
  /** The experimental Rust grid scrolls itself, so it keeps the toolbar layout. */
  protected readonly folderScreen = inject(BROWSE_SCREEN) === 'folder' && !rustGridEnabled();
  readonly showServerSearch = input(false);
  readonly serverSearchRequested = output<void>();

  state = inject(LibraryStateService);
  private router = inject(Router);
  private readonly openHandler = inject(ASSET_OPEN_HANDLER);
  private route = inject(ActivatedRoute);
  private readonly clipboard = inject(AdjustmentClipboardService);
  protected readonly batch = inject(BatchSyncService);
  private readonly injector = inject(Injector);
  private readonly layoutService = inject(LayoutService);
  private readonly renameSvc = inject(ASSET_RENAME_CAPABILITY);
  protected readonly dragMove = inject(DRAG_MOVE_CAPABILITY);

  onFolderAction(action: FolderAction): void {
    if (action === 'copy-settings') void this.onCopySettings();
    if (action === 'paste-settings') void this.onOpenPasteDialog();
    if (action === 'sync-settings') void this.onSyncSettings();
    if (action === 'export-recipes') this.exportRecipesVisible.set(true);
  }

  onDragMoveCollisionResolved(policy: DragMoveCollisionPolicy): void {
    this.dragMove.resolveCollision(policy);
  }

  onDismissDragMoveSummary(): void {
    this.dragMove.dismissSummary();
  }

  /** Active breakpoint — drives the source sidebar (inline pane vs phone
   * overlay drawer) and the toolbar action collapse. See `LayoutService`. */
  protected readonly layout = this.layoutService.layout;

  /** True while the phone source-picker drawer is open (#2280). */
  readonly sourceDrawerOpen = signal(false);
  openSourceDrawer(): void {
    this.sourceDrawerOpen.set(true);
  }

  /** Selecting a source from the phone drawer shares the inline tree's
   * FS-walk-vs-plain-id branch — see the `selectSidebarEntry` helper. */
  onDrawerSourceSelected(id: string): void {
    selectSidebarEntry(this.state, id);
  }

  // ── Copy / paste / sync develop settings (#944) ───────────────────────────
  /** True when the selective-paste dialog is open. */
  readonly pasteDialogVisible = signal(false);

  /** True when a focused asset exists to copy settings from. */
  readonly canCopySettings = computed(() => this.state.focusedAssetId() !== null);

  /** True when the clipboard has contents and ≥1 asset is selected to paste onto. */
  readonly canPasteSettings = computed(
    () => this.clipboard.hasContents() && this.state.selectedCount() >= 1,
  );

  /** True when a focused asset exists and ≥2 assets are selected (sync needs
   * at least one OTHER asset besides the focused source). */
  readonly canSyncSettings = computed(
    () => this.state.focusedAssetId() !== null && this.state.selectedCount() >= 2,
  );

  /** Clipboard source's filename, for the selective-paste dialog header. */
  readonly clipboardSourceLabel = signal('');
  readonly clipboardModel = signal<AdjustmentModel | null>(null);
  readonly pasteTargetIds = signal<readonly AssetId[]>([]);
  readonly pastePreviewTargets = signal<readonly AdjustmentModel[] | null>(null);
  readonly pastePreviewError = signal<string | null>(null);
  private pastePreviewGeneration = 0;
  private pasteSourceId: AssetId | null = null;
  readonly readPasteSourceBaseline = async (): Promise<WhiteBalanceBaseline> => {
    if (!this.pasteSourceId) throw new Error('Copy the source photo again.');
    const { BatchPreviewService } = await import('../../editor/copy-paste/batch-preview.service');
    return this.injector.get(BatchPreviewService).baseline(this.pasteSourceId);
  };

  constructor() {
    // ── URL (slug:relPath) → selection ─────────────────────────────────────
    // M2: read the MapleAddress from :slug + ** wildcard segments. With
    // paramsInheritanceStrategy:'always', :slug is inherited by the ** child
    // route so paramMap.get('slug') works here. We also subscribe to
    // route.url (which emits when the wildcard segments change) so that
    // navigating within the same library (same slug, different relPath) re-
    // triggers the address resolution.
    const applyRouteAddress = (slug: string): void => {
      // route.snapshot.url contains ONLY the wildcard (child) segments — no
      // leading slug segment — because :slug lives on the parent route.
      const segments = this.route.snapshot.url.map((s) => s.path);
      const addr = routeSegmentsToAddress(slug, segments);
      const addrStr = formatAddress(addr);
      if (this.state.selectedSourceId() === addrStr) return;
      this.state.openSelfHostedSubfolder(addr.relPath, addrStr);
    };

    this.route.paramMap.pipe(takeUntilDestroyed()).subscribe((pm) => {
      const slug = pm.get('slug');
      if (!slug) return;
      applyRouteAddress(slug);
    });

    // Re-fire when wildcard segments change (intra-library folder navigation).
    this.route.url.pipe(takeUntilDestroyed()).subscribe(() => {
      const slug = this.route.snapshot.paramMap.get('slug');
      if (!slug) return;
      applyRouteAddress(slug);
    });

    // ── Selection → URL + localStorage ──────────────────────────────────────
    // Mirror every address change back into the path-based URL.
    effect(() => {
      const id = this.state.selectedSourceId();
      if (!id || !id.includes(':')) return;
      try {
        const addr = parseAddress(id);
        TypedStorage.setRaw(LAST_SOURCE_KEY, id);
        const segments = addressToRouteSegments(addr, 'browse');
        void this.router.navigate(segments);
      } catch {
        // Legacy id or unparseable — ignore.
      }
    });
  }

  // ── Copy / paste / sync develop settings (#944) ───────────────────────────

  /** Copy the focused asset's full develop settings into the app clipboard. */
  async onCopySettings(): Promise<void> {
    this.pastePreviewError.set(null);
    const id = this.state.focusedAssetId();
    if (id == null) return;
    const label = this.state.focusedAsset()?.filename ?? id;
    try {
      const { BatchPreviewService } = await import('../../editor/copy-paste/batch-preview.service');
      const [model] = await this.injector.get(BatchPreviewService).readTargets([id]);
      this.clipboard.copyFrom(id, label, model);
    } catch (error) {
      this.pastePreviewError.set(error instanceof Error ? error.message : String(error));
      this.clipboard.clear();
    }
  }

  /** Paste every clipboard group onto every selected asset. */
  onPasteSettings(): void {
    void this._pasteToSelection();
  }

  async onOpenPasteDialog(): Promise<void> {
    if (!this.clipboard.hasContents()) return;
    const generation = ++this.pastePreviewGeneration;
    this.pasteSourceId = this.clipboard.entry()!.sourceAssetId;
    this.clipboardModel.set(structuredClone(this.clipboard.entry()!.model));
    this.clipboardSourceLabel.set(this.clipboard.entry()!.sourceLabel);
    this.pasteTargetIds.set([...this.state.selectedAssetIds()]);
    this.pastePreviewTargets.set(null);
    this.pastePreviewError.set(null);
    this.pasteDialogVisible.set(true);
    try {
      const { BatchPreviewService } = await import('../../editor/copy-paste/batch-preview.service');
      const targets = await this.injector
        .get(BatchPreviewService)
        .readTargets(this.pasteTargetIds());
      if (generation === this.pastePreviewGeneration) this.pastePreviewTargets.set(targets);
    } catch (error) {
      if (generation === this.pastePreviewGeneration)
        this.pastePreviewError.set(
          `Could not read settings: ${error instanceof Error ? error.message : String(error)}`,
        );
    }
  }

  onPasteDialogDismiss(): void {
    this.pastePreviewGeneration++;
    this.pasteDialogVisible.set(false);
    this.pastePreviewError.set(null);
  }

  async onPasteDialogConfirm(choice: {
    groups: readonly AdjustmentGroupId[];
    relativeWhiteBalance: boolean;
    sourceBaseline?: WhiteBalanceBaseline;
  }): Promise<void> {
    const source = this.clipboardModel();
    if (!source || !this.pastePreviewTargets() || this.pastePreviewError()) return;
    const ids = this.pasteTargetIds();
    this.onPasteDialogDismiss();
    const { buildGroupPatch } = await import('../../editor/copy-paste/adjustment-groups');
    void this._runBatch(ids, buildGroupPatch(source, choice.groups), {
      sourceAssetId: this.pasteSourceId ?? undefined,
      source,
      ...choice,
    });
  }

  /**
   * Apply the focused asset's own current settings across the rest of the
   * multi-selection — no prior copy step. Writes to `selection minus
   * focused` only; the source asset is never re-written.
   */
  async onSyncSettings(): Promise<void> {
    const focusedId = this.state.focusedAssetId();
    if (focusedId == null) return;
    const { BatchPreviewService } = await import('../../editor/copy-paste/batch-preview.service');
    const preview = this.injector.get(BatchPreviewService);
    const generation = ++this.pastePreviewGeneration;
    this.pasteSourceId = focusedId;
    this.clipboardSourceLabel.set(this.state.focusedAsset()?.filename ?? focusedId);
    this.pasteTargetIds.set([...this.state.selectedAssetIds()].filter((id) => id !== focusedId));
    this.pastePreviewTargets.set(null);
    this.pastePreviewError.set(null);
    this.pasteDialogVisible.set(true);
    try {
      const [source] = await preview.readTargets([focusedId]);
      const targets = await preview.readTargets(this.pasteTargetIds());
      if (generation !== this.pastePreviewGeneration) return;
      this.clipboardModel.set(source);
      this.pastePreviewTargets.set(targets);
    } catch (error) {
      if (generation === this.pastePreviewGeneration)
        this.pastePreviewError.set(error instanceof Error ? error.message : String(error));
    }
  }

  /** Build the clipboard's group patch and write it onto every currently
   * selected asset — the shared tail of "paste all" and selective paste. */
  private async _pasteToSelection(groups?: readonly AdjustmentGroupId[]): Promise<void> {
    const entry = this.clipboard.entry();
    if (!entry) return;
    const ids = [...this.state.selectedAssetIds()];
    const { buildGroupPatch, ALL_ADJUSTMENT_GROUP_IDS } =
      await import('../../editor/copy-paste/adjustment-groups');
    void this._runBatch(ids, buildGroupPatch(entry.model, groups ?? ALL_ADJUSTMENT_GROUP_IDS));
  }

  /**
   * Run one batch transfer (#2436). Remembers the patch so "Retry failed"
   * re-runs the same edit rather than whatever the clipboard holds by then —
   * the clipboard and the selection can both change while a run is in
   * flight, and a retry must repeat the run it is reporting on.
   */
  private _lastBatchPatch: Partial<AdjustmentModel> | null = null;

  private async _runBatch(
    ids: readonly AssetId[],
    patch: Partial<AdjustmentModel>,
    transfer?: AdjustmentTransferRequest,
  ): Promise<void> {
    if (Object.keys(patch).length === 0 || ids.length === 0) return;
    const summary = await this.batch.apply(ids, patch, transfer);
    // Only a run that actually happened owns the retry patch. A refused
    // request (one already in flight) returns null, and overwriting here
    // would point "Retry failed" at a patch the reported run never used
    // (Copilot review on #3312).
    if (summary) this._lastBatchPatch = patch;
  }

  /** Re-run just the assets the last batch could not write. */
  onRetryFailedBatch(): void {
    const patch = this._lastBatchPatch;
    void this.batch.retryFailed(patch ?? undefined);
  }

  // ── Page unload — flush pending XMP writes ───────────────────────────────
  @HostListener('window:beforeunload')
  onBeforeUnload(): void {
    void this.state.flushPendingXmpWrites();
  }

  // ── Keyboard shortcuts ────────────────────────────────────────────────────
  // A verbatim `browse-shell-keyboard.ts` extraction (matching
  // editor-shell-keyboard.ts / preview-shell-keyboard.ts) was tried here and
  // reverted: fallow's changed-vs-base attribution has no way to recognize a
  // byte-for-byte moved function as "pre-existing" — a brand-new file makes
  // its contents 100% "introduced", which flips this CRITICAL finding (and
  // several duplication findings against the structurally-similar
  // editor-shell-keyboard.ts) from gate-exempt (inherited) to gate-failing
  // (introduced), i.e. strictly worse than leaving it in place. This handler
  // predates the #2280 responsive slice and its complexity is pre-existing
  // and out of scope for this PR — see fallow-audit-web findings on PR #2293.
  @HostListener('document:keydown', ['$event'])
  // fallow-ignore-next-line complexity
  onKeydown(e: KeyboardEvent): void {
    // Native fields own their keyboard interaction, including select navigation.
    const target = e.target as HTMLElement;
    if (
      target instanceof HTMLInputElement ||
      target instanceof HTMLTextAreaElement ||
      target instanceof HTMLSelectElement ||
      target.isContentEditable
    )
      return;

    // ⌘⌥S / Ctrl+Alt+S — toggle sidebar
    if ((e.metaKey || e.ctrlKey) && e.altKey && (e.key === 's' || e.key === 'S')) {
      this.state.toggleSidebar();
      e.preventDefault();
      return;
    }

    // Copy / paste / selective-paste develop settings (#944). Checked in
    // this order so ⌘⇧V (selective) doesn't also fire the bare ⌘V branch.
    // Suppressed while the selective-paste dialog is up so ⌘V can't fire a
    // full paste behind the open dialog.
    const meta = (e.metaKey || e.ctrlKey) && !this.pasteDialogVisible();
    if (meta && !e.altKey && (e.key === 'c' || e.key === 'C')) {
      this.onCopySettings();
      e.preventDefault();
      return;
    }
    if (meta && e.shiftKey && (e.key === 'v' || e.key === 'V')) {
      this.onOpenPasteDialog();
      e.preventDefault();
      return;
    }
    if (meta && !e.shiftKey && !e.altKey && (e.key === 'v' || e.key === 'V')) {
      this.onPasteSettings();
      e.preventDefault();
      return;
    }

    // Chords owned by the browser (⌘X cut, ⌘P print, Ctrl+U view-source,
    // ⌘← back) must not double as bare-key culling or navigation (#5626).
    if (e.metaKey || e.ctrlKey || e.altKey) return;

    // Escape: exit Select mode without touching the selection (#2404) — the
    // batch-metadata / pano / paste pills stay enabled off selectedCount(),
    // so this only leaves the toggle-on-click behaviour, not the selection.
    if (e.key === 'Escape' && this.state.isSelecting()) {
      this.state.exitSelectMode();
      e.preventDefault();
      return;
    }

    const fid = this.state.focusedAssetId();

    // F2: inline rename the focused asset (#2637) — the field opens over the
    // focused tile (`maple-asset-tile`), the same shared field the Info
    // panel's filename row opens.
    if (e.key === 'F2' && fid) {
      const asset = this.state.focusedAsset();
      if (asset) this.renameSvc.startEditing(asset);
      e.preventDefault();
      return;
    }

    // 1–5: star rating
    if (['1', '2', '3', '4', '5'].includes(e.key) && fid) {
      this.state.setRating(fid, Number(e.key));
      e.preventDefault();
      return;
    }

    // 0: clear rating
    if (e.key === '0' && fid) {
      this.state.setRating(fid, 0);
      e.preventDefault();
      return;
    }

    // P: pick
    if ((e.key === 'p' || e.key === 'P') && fid) {
      const asset = this.state.focusedAsset();
      if (asset) {
        this.state.setFlag(fid, asset.flag === 'pick' ? 'unflagged' : 'pick');
      }
      e.preventDefault();
      return;
    }

    // X: reject
    if ((e.key === 'x' || e.key === 'X') && fid) {
      const asset = this.state.focusedAsset();
      if (asset) {
        this.state.setFlag(fid, asset.flag === 'reject' ? 'unflagged' : 'reject');
      }
      e.preventDefault();
      return;
    }

    // U: clear flag
    if ((e.key === 'u' || e.key === 'U') && fid) {
      this.state.setFlag(fid, 'unflagged');
      e.preventDefault();
      return;
    }

    // Arrow keys: navigate grid
    if (e.key === 'ArrowRight' || e.key === 'ArrowDown') {
      this.state.focusNext();
      e.preventDefault();
      return;
    }
    if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') {
      this.state.focusPrev();
      e.preventDefault();
      return;
    }

    // Enter on focused asset — navigate to Preview
    if (e.key === 'Enter' && fid) {
      // Controls own native Enter activation, including the grid's tile buttons.
      if (target instanceof Element && target.closest('button, [role="button"], a[href]')) return;
      e.preventDefault();
      const asset = this.state.focusedAsset();
      if (asset && this.openHandler?.(asset)) return;
      void this.router.navigate(viewRouteCommands(fid));
      return;
    }
  }
}
