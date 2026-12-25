// Shared full-template fixture for the PreviewShell specs. Extracted so the
// route-resolution spec and the responsive/info-pane specs share one TestBed
// setup rather than duplicating it — and so neither file grows past the
// changed-file LOC headroom gate.

import { TestBed } from '@angular/core/testing';
import { ActivatedRoute, Router, convertToParamMap } from '@angular/router';
import { signal, type Provider, type WritableSignal } from '@angular/core';
import { of } from 'rxjs';
import { vi } from 'vitest';

import { PreviewShellComponent } from './preview-shell.component';
import { PREVIEW_VIDEO_ACCESS, type PreviewVideoAccess } from './preview-video-access';
import { LibraryStateService } from '../../state/library-state.service';
import { LIBRARY_BACKEND } from '../../workspace/library-backend.token';
import { LayoutService, type MapleLayout } from '@maple-ui';
import type { Asset } from '../../models/asset';

export const STUB_ASSET: Asset = {
  id: 'library:2026/a.jpg',
  filename: '2026/a.jpg',
  folderId: 'folder-1',
  rating: 0,
  flag: 'unflagged',
  colorLabel: null,
  thumbnailGradient: '',
  aspectRatio: 1.5,
};

/** Full-template fixture (via `TestBed.createComponent`) for the bottom
 * action bar, in server-backed mode (`LIBRARY_BACKEND`).
 *
 * The returned `layout` signal is the one backing `LayoutService`, so a test
 * can drive a viewport resize by setting it and re-running change detection. */
export function setupFixture(
  opts: {
    navigate?: ReturnType<typeof vi.fn>;
    layout?: MapleLayout;
    videoAccess?: PreviewVideoAccess;
    providers?: Provider[];
    photos?: Asset[];
  } = {},
) {
  const navigate = opts.navigate ?? vi.fn();
  const failedThumbnailId = signal<string | undefined>(undefined);
  const state = {
    backend: 'self-hosted',
    assets: () => [{ id: STUB_ASSET.id, filename: STUB_ASSET.filename }],
    assetsInSelectedFolder: () => opts.photos ?? [],
    focusedAsset: signal<Asset | null>(STUB_ASSET),
    focusedAssetId: signal<string | undefined>(STUB_ASSET.id),
    selectAsset: vi.fn(),
    openSelfHostedSubfolder: vi.fn(),
    hydrateSelfHostedFsAsset: vi.fn(() => null),
    subscribeThumbUrl: vi.fn(() => () => {}),
    subscribePreviewUrl: vi.fn(() => () => {}),
    ensureThumbnailUrl: vi.fn(),
    thumbnailFailed: (id: string) => failedThumbnailId() === id,
    cancelQueuedThumbnail: vi.fn(),
    flushPendingXmpWrites: vi.fn(),
    setFlag: vi.fn(),
    setRating: vi.fn(),
    focusNext: vi.fn(),
    focusPrev: vi.fn(),
    apiIdFor: vi.fn().mockReturnValue(undefined),
    lensCorrectionsFor: vi.fn().mockReturnValue({
      hasLensCorrections: false,
      lensCorrectionCaInert: true,
    }),
  };
  const route = {
    url: of([]),
    snapshot: { paramMap: convertToParamMap({}), url: [] },
  };
  // Defaults to 'tablet' (tablet+) so the pre-existing (layout-agnostic)
  // tests keep exercising the same DOM shape they always have.
  const layout: WritableSignal<MapleLayout> = signal(opts.layout ?? 'tablet');

  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    imports: [PreviewShellComponent],
    providers: [
      ...(opts.videoAccess ? [{ provide: PREVIEW_VIDEO_ACCESS, useValue: opts.videoAccess }] : []),
      { provide: ActivatedRoute, useValue: route },
      { provide: Router, useValue: { navigate } },
      { provide: LibraryStateService, useValue: state },
      { provide: LIBRARY_BACKEND, useValue: 'self-hosted' },
      { provide: LayoutService, useValue: { layout } },
      ...(opts.providers ?? []),
    ],
  });
  const fixture = TestBed.createComponent(PreviewShellComponent);
  fixture.detectChanges();
  return { fixture, navigate, state, layout, failedThumbnailId };
}
