// PreviewShellComponent — fast, static-image preview surface (#Web Preview
// Surface, Task 3).
//
// Renders a plain cached JPEG (grid thumbnail → display preview) with NO
// EditSession/canvas/WASM pipeline — this is the "just show me the photo"
// surface, distinct from the full canvas-first EditorShell.
//
// Route resolution is copied verbatim from EditorShellComponent.applyRouteAddress
// (see editor-shell.component.ts) so slug/fs/imported deep-links resolve
// identically between /edit/:slug/** and /view/:slug/**.
//
// Surface contents: header (back + filename) + fit-to-screen image +
// left filmstrip (routeMode "view") + Flag/Edit/Info bottom bar + prev/next
// navigation via swipe/arrow-keys + rating/flag shortcuts. Edit reaches the
// canvas-first editor (the S5 editor was retired once it reached feature
// parity, epic #1807).

import {
  ChangeDetectionStrategy,
  Component,
  HostListener,
  OnDestroy,
  computed,
  effect,
  inject,
  signal,
} from '@angular/core';
import { takeUntilDestroyed } from '@angular/core/rxjs-interop';
import { ActivatedRoute, Router } from '@angular/router';
import { LibraryStateService } from '../../state/library-state.service';
import type { AssetId } from '../../models/asset';
import { MuiButtonComponent } from '@maple-ui';
import { MuiActionButtonComponent } from '@maple-ui';
import { InfoPanelComponent } from '../../info/info-panel.component';
import { fromMuiFlagState, toMuiFlagState } from '../../info/info-panel.vm';
import { MuiRatingFlagsComponent } from '@maple-ui';
import type { MuiRatingFlagState } from '@maple-ui';
import { MuiSheetShellComponent } from '@maple-ui';
import { LayoutService } from '@maple-ui';
import { basenameOf, openHydratedFsParent } from '../shell-helpers';
import { getPersistedFile } from '../../folder-access/file-cache';
import { formatAddress, parseAddress, toApiPath } from '../../addressing/maple-address';
import {
  routeSegmentsToAddress,
  routeFileCacheId,
  viewRouteCommands,
  editRouteCommands,
} from '../../addressing/route-address';
import { previewKeyAction } from './preview-shell-keyboard';
import { PREVIEW_SCREEN } from './preview-screen';
import { ViewerChrome } from './viewer-chrome';
import { ViewerBarComponent } from '../../components/viewer-bar/viewer-bar.component';
import { FilmstripComponent } from '../../components/filmstrip/filmstrip.component';
import { STORAGE_KEYS, TypedStorage } from '@maple-ui/util';
import { PREVIEW_VIDEO_ACCESS } from './preview-video-access';
import { PreviewMotionClip } from './preview-motion-clip';
import { addressForAbsPath } from '../../addressing/address-for-abs-path';

/** Horizontal swipe distance (px) past which a pointerdown→pointerup drag on
 * `.preview-image-wrap` counts as a prev/next gesture rather than a tap. */
const SWIPE_THRESHOLD_PX = 40;

@Component({
  selector: 'preview-shell',
  standalone: true,
  imports: [
    MuiButtonComponent,
    MuiActionButtonComponent,
    MuiRatingFlagsComponent,
    InfoPanelComponent,
    MuiSheetShellComponent,
    FilmstripComponent,
    ViewerBarComponent,
  ],
  templateUrl: './preview-shell.component.html',
  styleUrl: './preview-shell.component.scss',
  host: { class: 'block w-screen h-dvh overflow-hidden bg-[color:var(--pro-canvas)]' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class PreviewShellComponent implements OnDestroy {
  state = inject(LibraryStateService);
  private route = inject(ActivatedRoute);
  private router = inject(Router);
  private layoutService = inject(LayoutService);
  private videoAccess = inject(PREVIEW_VIDEO_ACCESS);
  readonly motion = new PreviewMotionClip(this.state.focusedAsset, this.videoAccess);

  protected readonly bar = inject(PREVIEW_SCREEN) === 'bar';

  readonly thumbUrl = signal<string | undefined>(undefined);
  readonly previewUrl = signal<string | undefined>(undefined);
  readonly sidecarLoadError = computed(() => {
    const id = this.state.focusedAssetId();
    return id ? (this.state.sidecarLoadError?.(id) ?? null) : null;
  });
  readonly imageUnavailable = computed(() => {
    const id = this.state.focusedAssetId();
    return !!id && !this.thumbUrl() && !this.previewUrl() && this.state.thumbnailFailed(id);
  });
  private unsubThumb?: () => void;
  private unsubPreview?: () => void;

  /** Flag popover open/closed (Flag button in the bottom action bar). */
  readonly flagOpen = signal(false);
  /** True when the filmstrip is collapsed — the rail shrinks from 110px to the FILM tab (#1542). */
  readonly filmstripCollapsed = signal(false);
  /** Info sheet/pane open/closed (Info button in the bottom action bar).
   * Initialises from the persisted `cm.preview.infoOpen` preference at
   * tablet+ (defaulting to open), and from `false` below the tablet
   * breakpoint — the phone bottom sheet keeps its own always-starts-closed
   * session state and never reads or writes the persisted preference (#2405:
   * a sheet covering the photo on every Preview open is the wrong default
   * for the surface whose whole purpose is showing the photo). */
  readonly infoOpen = signal(this.initialInfoOpen());

  protected readonly viewer = this.bar
    ? new ViewerChrome({ infoOpen: this.infoOpen, close: () => this.goBack() })
    : null;

  /** Pointer position at the last `pointerdown` on `.preview-image-wrap`,
   * used to classify the matching `pointerup` as a horizontal swipe. */
  private swipeStart: { x: number; y: number; pointerId: number; target: HTMLElement } | null =
    null;

  /** True at the tablet/desktop breakpoint — the shared `LayoutService`
   * signal every shell reads (see root-shell.component.ts). Below this,
   * Info renders in the phone `<mui-sheet-shell>`; at/above it, Info
   * renders as a right-side pane inline in the template. */
  readonly isTabletPlus = computed(() => this.layoutService.layout() !== 'phone');

  readonly assetName = computed<string>(() => {
    const a = this.state.focusedAsset();
    return a ? basenameOf(a.filename) : '';
  });

  /** Tokenized URL consumed directly by <video>; media elements cannot use
   * the bearer-token HttpInterceptor used for image Blob requests. */
  readonly videoUrl = computed<string | undefined>(() => {
    const asset = this.state.focusedAsset();
    const token = this.videoAccess?.bearer();
    if (!asset?.isVideo || !token) return undefined;
    const query = new URLSearchParams({ token });
    if (asset.absPath) {
      query.set('path', asset.absPath);
      return `${this.videoAccess!.apiBase}/video/fs?${query.toString()}`;
    }
    const address = parseAddress(asset.id);
    if (!address.slug || !address.relPath) return undefined;
    return `${this.videoAccess!.apiBase}/video/${toApiPath(address)}?${query.toString()}`;
  });

  constructor() {
    this.route.url.pipe(takeUntilDestroyed()).subscribe(() => this.applyRouteAddress());
    // Re-subscribe image URLs whenever the focused asset changes.
    effect(() => {
      const id = this.state.focusedAssetId();
      this.unsubThumb?.();
      this.unsubPreview?.();
      this.thumbUrl.set(undefined);
      this.previewUrl.set(undefined);
      if (!id) return;
      // On a direct /view navigation (deep link, protocol handler, imported
      // file) no grid tile has necessarily mounted yet to kick off thumbnail
      // extraction the way `asset-thumb`/`library-cell` do on render — so
      // explicitly ensure it here too, mirroring that same
      // `ensureThumbnailUrl` + `subscribeThumbUrl` pairing. `subscribePreviewUrl`
      // already self-triggers its own load for the self-hosted address path
      // (see LibraryCache.subscribePreviewUrl); this covers the remaining
      // FSA/imported/direct path, which only ever delegates to
      // `subscribeThumbUrl` and never calls `ensureThumbnailUrl` on its own.
      const asset = this.state.focusedAsset();
      if (asset) this.state.ensureThumbnailUrl(asset);
      this.unsubThumb = this.state.subscribeThumbUrl(id, (u) => this.thumbUrl.set(u));
      this.unsubPreview = this.state.subscribePreviewUrl(id, (u) => this.previewUrl.set(u));
    });
    // Re-seed `infoOpen` whenever the viewport crosses the tablet breakpoint.
    // The docked pane and the phone bottom sheet share this one signal, so a
    // window resized down from tablet+ with the pane open would otherwise hand
    // the sheet an already-open state and cover the photo — the exact default
    // the phone branch exists to avoid. Reading only `isTabletPlus()` keeps
    // this effect to layout changes, so it never clobbers an in-session
    // toggle at a steady width, and it deliberately does not write through to
    // storage: crossing a breakpoint is not the user expressing a preference.
    effect(() => {
      this.infoOpen.set(this.isTabletPlus() && !this.bar ? this.persistedInfoOpen() : false);
    });
    // If focused on an fs: asset, canonicalise the route to its slug:relPath address
    // as soon as registeredFolders are available.
    effect(() => {
      const id = this.state.focusedAssetId();
      if (!id || !id.startsWith('fs:')) return;
      const folders = this.state.registeredFolders?.() ?? [];
      if (folders.length === 0) return;
      const absPath = id.slice(3);
      const address = addressForAbsPath(absPath, folders);
      if (address) {
        const canonicalId = formatAddress(address);
        void this.router.navigate(viewRouteCommands(canonicalId), {
          replaceUrl: true,
          queryParamsHandling: 'preserve',
        });
      }
    });
    this.applyRouteAddress();
  }

  ngOnDestroy(): void {
    this.clearSwipe();
    this.unsubThumb?.();
    this.unsubPreview?.();
  }

  goBack(): void {
    const returnTo = this.route.snapshot.queryParamMap.get('returnTo');
    if (returnTo === '/search' || returnTo?.startsWith('/search?')) {
      void this.router.navigateByUrl(returnTo);
      return;
    }
    // BrowseShell is the single library surface at every width (web
    // responsive foundation, #2279 — `/library` now just redirects here).
    void this.router.navigate(['/browse']);
  }
  edit(): void {
    const id = this.state.focusedAssetId();
    if (this.sidecarLoadError()) return;
    // The canvas-first editor reached feature parity and the S5 editor was
    // retired (epic #1807) — Edit now goes straight to it.
    if (id) void this.router.navigate(editRouteCommands(id));
  }

  // ── Info pane persisted state (#2405) ────────────────────────────────────

  /** The stored tablet+ preference, defaulting to open. Never consulted at
   * phone width. */
  private persistedInfoOpen(): boolean {
    return TypedStorage.get<boolean>(STORAGE_KEYS.PREVIEW_INFO_OPEN) ?? true;
  }

  /** `infoOpen`'s seed value, read once at construction. Tablet+ reads the
   * persisted preference (defaulting open); below the tablet breakpoint the
   * phone sheet always starts closed and the preference is never consulted.
   * Under the viewer bar the photo has the whole screen until Info is asked for. */
  private initialInfoOpen(): boolean {
    return this.bar || this.layoutService.layout() === 'phone' ? false : this.persistedInfoOpen();
  }

  /** Info button toggle handler. Writes through to the persisted preference
   * only at tablet+ — a phone-width toggle only ever flips the transient
   * bottom-sheet `infoOpen` signal, matching the "phone keeps its own
   * always-starts-closed state" rule. */
  toggleInfo(): void {
    this.setInfoOpen(!this.infoOpen());
  }

  setInfoOpen(open: boolean): void {
    this.infoOpen.set(open);
    if (this.isTabletPlus() && !this.bar) {
      TypedStorage.set(STORAGE_KEYS.PREVIEW_INFO_OPEN, open);
    }
  }

  protected open(id: AssetId): void {
    this.state.selectAsset(id);
    void this.router.navigate(viewRouteCommands(id), { queryParamsHandling: 'preserve' });
  }

  // ── Prev/next navigation (swipe + arrow keys) ────────────────────────────

  goNext(): void {
    this.state.focusNext();
    const id = this.state.focusedAssetId();
    if (id) void this.router.navigate(viewRouteCommands(id), { queryParamsHandling: 'preserve' });
  }

  goPrev(): void {
    this.state.focusPrev();
    const id = this.state.focusedAssetId();
    if (id) void this.router.navigate(viewRouteCommands(id), { queryParamsHandling: 'preserve' });
  }

  // ── Keyboard shortcuts (nav + rating + flag) ─────────────────────────────
  // Complexity is pre-existing and unrelated to the MW3 info-panel migration
  // (that touched only the flag popover's markup below, not this handler's
  // branching) — same inherited-finding reasoning as browse-shell.component.ts's
  // onKeydown suppression (#2293).
  @HostListener('document:keydown', ['$event'])
  // fallow-ignore-next-line complexity
  onKeydown(e: KeyboardEvent): void {
    // Focused controls own their keys; photo tiles retain Preview paging (#4034).
    if (this.viewer?.handleKey(e)) return;
    const target = e.target as HTMLElement;
    if (
      target instanceof HTMLInputElement ||
      target instanceof HTMLTextAreaElement ||
      (target instanceof HTMLButtonElement &&
        !target.closest('editor-filmstrip maple-asset-thumb, app-viewer-bar')) ||
      target instanceof HTMLSelectElement ||
      target.isContentEditable
    )
      return;

    if (e.metaKey || e.ctrlKey || e.altKey) return;

    const action = previewKeyAction(e.key);
    if (!action) return;

    switch (action.kind) {
      case 'next':
        this.goNext();
        break;
      case 'prev':
        this.goPrev();
        break;
      case 'rating': {
        const id = this.state.focusedAssetId();
        if (id) this.state.setRating(id, action.value);
        break;
      }
      case 'flag': {
        const id = this.state.focusedAssetId();
        if (id) this.state.setFlag(id, action.flag);
        break;
      }
    }
    e.preventDefault();
  }

  // ── Flag popover — mui-rating-flags wiring (Maple UI migration #3030) ──
  // Same `LibraryStateService.setRating`/`setFlag` mutators as the keyboard
  // shortcuts above; mirrors `InfoPanelComponent`'s wiring of the same
  // molecule (see `info-panel.vm.ts` for the Flag↔MuiRatingFlagState map).

  protected readonly flagPopoverDisabled = computed(() => this.state.focusedAsset() === null);
  protected readonly flagPopoverRating = computed(() => this.state.focusedAsset()?.rating ?? 0);
  protected readonly flagPopoverFlag = computed(() =>
    toMuiFlagState(this.state.focusedAsset()?.flag ?? 'unflagged'),
  );

  protected onFlagPopoverRatingChange(rating: number): void {
    const id = this.state.focusedAssetId();
    if (id) this.state.setRating(id, rating);
  }

  protected onFlagPopoverFlagChange(state: MuiRatingFlagState): void {
    const id = this.state.focusedAssetId();
    if (id) this.state.setFlag(id, fromMuiFlagState(state));
  }

  // ── Touch swipe (prev/next) ──────────────────────────────────────────────

  onImagePointerDown(e: PointerEvent): void {
    // A second finger ends photo paging rather than replacing its origin.
    // Native vertical panning/pinch can also cancel the tracked pointer.
    if (!e.isPrimary || e.button !== 0) {
      this.clearSwipe();
      return;
    }
    if (!(e.currentTarget instanceof HTMLElement)) return;
    this.clearSwipe();
    const target = e.currentTarget;
    this.swipeStart = { x: e.clientX, y: e.clientY, pointerId: e.pointerId, target };
    // The surface contains images only; video controls stop pointerdown.
    // Capture keeps the release attached to this gesture over the filmstrip.
    target.setPointerCapture?.(e.pointerId);
  }

  @HostListener('document:pointerup', ['$event'])
  onImagePointerUp(e: PointerEvent): void {
    const start = this.swipeStart;
    if (!start || start.pointerId !== e.pointerId) return;
    this.clearSwipe();
    const dx = e.clientX - start.x;
    const dy = e.clientY - start.y;
    this.viewer?.release(dx, dy);
    if (Math.abs(dx) <= SWIPE_THRESHOLD_PX || Math.abs(dx) <= Math.abs(dy)) return;
    if (dx > 0) {
      this.goPrev();
    } else {
      this.goNext();
    }
  }

  @HostListener('document:pointercancel', ['$event'])
  onImagePointerCancel(e: PointerEvent): void {
    if (this.swipeStart?.pointerId === e.pointerId) this.clearSwipe();
  }

  private clearSwipe(): void {
    const start = this.swipeStart;
    this.swipeStart = null;
    if (start?.target.hasPointerCapture?.(start.pointerId))
      start.target.releasePointerCapture(start.pointerId);
  }

  // ── Route address resolution (copied verbatim from EditorShellComponent) ──
  // Complexity is pre-existing and unrelated to the MW3 info-panel migration
  // — this method's branching is unchanged (only its `openHydratedFsParent`
  // call site was updated to the shared `shell-helpers.ts` extraction). Same
  // inherited-finding reasoning as browse-shell.component.ts's onKeydown
  // suppression (#2293).
  // fallow-ignore-next-line complexity
  private applyRouteAddress(): void {
    this.clearSwipe();
    const slug = this.route.snapshot.paramMap.get('slug');
    if (slug) {
      const segments = this.route.snapshot.url.map((s) => s.path);
      if (this.state.backend === 'self-hosted' && slug.startsWith('fs:')) {
        const fullId =
          slug === 'fs:'
            ? `fs:/${segments.join('/')}`
            : segments.length > 0
              ? `${slug}/${segments.join('/')}`
              : slug;
        const synth = this.state.hydrateSelfHostedFsAsset(fullId as AssetId);
        if (synth?.absPath) {
          this.state.selectAsset(synth.id);
          openHydratedFsParent(this.state, synth);
          if ((this.state.registeredFolders?.() ?? []).length === 0) {
            this.state.loadFolderTree?.();
          }
          return;
        }
      }
      const addr = routeSegmentsToAddress(slug, segments);
      const addrStr = formatAddress(addr);
      const assets = this.state.assets();
      const target = assets.find((a) => a.id === addrStr);
      if (target) {
        this.state.selectAsset(target.id);
        return;
      }
      // Entry points that historically routed a raw (non-address) id straight
      // to `/library/editor/:id` — Search, People, Pano, deep-links — now go
      // through `viewRouteCommands()`, which passes such ids through as a
      // single `:slug` segment (see route-address.ts). `formatAddress({slug:
      // rawId, relPath: ''})` yields `"rawId:"` (trailing colon), which never
      // matches `asset.id === rawId` above — so check the raw slug directly
      // before falling through to the self-hosted-synth / cache-hydration
      // paths below, mirroring what `/library/editor/:id` did.
      const rawMatch = assets.find((a) => a.id === slug);
      if (rawMatch) {
        this.state.selectAsset(rawMatch.id);
        return;
      }
      if (this.state.backend === 'self-hosted') {
        const synth = this.state.hydrateSelfHostedFsAsset(addrStr as AssetId);
        if (synth) {
          this.state.selectAsset(synth.id);
          // Load the parent folder (siblings → filmstrip) via the parent
          // address. synth.folderId is the parent's `slug:relPath` (post-cutover
          // the synth no longer carries an absPath to derive the dir from).
          const parentRelPath = parseAddress(synth.folderId).relPath;
          this.state.openSelfHostedSubfolder(parentRelPath, synth.folderId, synth.id);
          return;
        }
      }
      void this.hydrateFromCache(routeFileCacheId(slug, addr.relPath));
      return;
    }

    const id = this.route.snapshot.paramMap.get('id');
    if (!id) return;

    const assets = this.state.assets();
    const target =
      id === 'first' ? this.state.assetsInSelectedFolder()[0] : assets.find((a) => a.id === id);

    if (target) {
      this.state.selectAsset(target.id);
      return;
    }

    // Note: the legacy `fs:<absPath>` scheme is retired (post-M2 cutover).
    // Deep-links that used it fall through to the file-cache path below,
    // which redirects to Browse if the file is not in the session cache.

    if (assets.length > 0) {
      this.state.selectAsset(assets[0].id);
      return;
    }

    void this.hydrateFromCache(id);
  }

  private async hydrateFromCache(id: string): Promise<void> {
    if (id === 'first') return;
    try {
      const record = await getPersistedFile(id);
      if (!record) {
        void this.router.navigate(['/']);
        return;
      }
      const bytes = new Uint8Array(await record.file.arrayBuffer());
      this.state.enterSingleFileWorkspace(bytes, record.filename, id, false, record.xmp);
    } catch (err) {
      console.error('PreviewShell: hydrateFromCache failed', err);
      void this.router.navigate(['/']);
    }
  }
}
