// TimelineView — component-level test exercising the single-query
// pagination -> client-side Year/Month/folder fold path. See
// docs/superpowers/specs/2026-07-07-timeline-single-query-client-bucketing-design.md.

import { TestBed } from '@angular/core/testing';
import { provideHttpClient } from '@angular/common/http';
import { provideHttpClientTesting } from '@angular/common/http/testing';
import { provideRouter, Router } from '@angular/router';
import { of } from 'rxjs';
import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';

import { TimelineViewComponent } from './timeline-view.component';
import { MAX_CONCURRENT_THUMB_LOADS } from '../../state/thumb-load-bound';
import { LibraryStateService } from '../../state/library-state.service';
import { TimelineStateService } from '../../state/timeline-state.service';
import { SearchService, SearchParams } from '../../api/search.service';
import { FilesystemBrowseService } from '../../api/filesystem-browse.service';
import { LIBRARY_BACKEND } from '../../workspace/library-backend.token';
import { API_BASE_URL } from '../../workspace/api-base-url.token';
import { provideSelfHostedWorkspace } from '../../workspace/self-hosted-workspace.providers';
import { AuthService } from '../../auth/auth.service';
import { FsBrowseStub, SearchStub, clearPrefKeys, makeResult } from './timeline-view.test-helpers';

beforeEach(clearPrefKeys);
afterEach(clearPrefKeys);

describe('TimelineViewComponent', () => {
  let library: LibraryStateService;
  let timeline: TimelineStateService;
  let searchStub: SearchStub;

  // Recording stub so tests can verify observer wiring AND manually fire
  // intersection callbacks (there's no real IntersectionObserver in
  // jsdom). visibilityObserver is constructed first, sentinelObserver
  // second — `ioCalls[1]` is always the sentinel one.
  let ioCalls: Array<{ root: Element | null; callbacks: IntersectionObserverCallback }> = [];
  let ioObservedTargets: HTMLElement[] = [];

  beforeEach(() => {
    ioCalls = [];
    ioObservedTargets = [];
    const ioStub = class {
      constructor(callback: IntersectionObserverCallback, options?: IntersectionObserverInit) {
        ioCalls.push({ root: (options?.root as Element | null) ?? null, callbacks: callback });
      }
      observe(t: Element): void {
        ioObservedTargets.push(t as HTMLElement);
      }
      unobserve(): void {}
      disconnect(): void {}
    };
    const roStub = class {
      observe(): void {}
      unobserve(): void {}
      disconnect(): void {}
    };
    (globalThis as { ResizeObserver?: unknown }).ResizeObserver = roStub;
    (globalThis as { IntersectionObserver?: unknown }).IntersectionObserver = ioStub;

    searchStub = new SearchStub();
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        provideHttpClient(),
        provideHttpClientTesting(),
        provideSelfHostedWorkspace(),
        { provide: LIBRARY_BACKEND, useValue: 'self-hosted' },
        { provide: API_BASE_URL, useValue: '/api' },
        { provide: SearchService, useValue: searchStub },
        { provide: FilesystemBrowseService, useValue: new FsBrowseStub() },
      ],
    });
    library = TestBed.inject(LibraryStateService);
    timeline = TestBed.inject(TimelineStateService);
    library.registeredFolders.set([
      {
        id: 'lib-1',
        slug: 'lib',
        path: '/Lib',
        label: 'Lib',
        last_scan: null,
        file_count: 0,
        created_at: '2026-01-01T00:00:00.000Z',
      },
    ]);
    library.sidebarTree.set([
      { kind: 'folder', id: 'lib:', label: 'Lib', count: null, absPath: '/Lib' },
    ]);
  });

  it('renders empty-state copy when no scope is selected', () => {
    library.selectedSourceId.set('');
    const fixture = TestBed.createComponent(TimelineViewComponent);
    fixture.detectChanges();
    expect(fixture.nativeElement.textContent).toContain('Pick a library or folder');
    expect(searchStub.search).not.toHaveBeenCalled();
  });

  it('restarts page zero when the owner picker changes and Clear returns to all owners', async () => {
    const owner = '111111111111111111111111';
    TestBed.inject(AuthService).user.set({ id: owner, email: 'me@example.com', role: 'owner' });
    library.selectedSourceId.set('lib:');
    const fixture = TestBed.createComponent(TimelineViewComponent);
    fixture.detectChanges();
    await new Promise((resolve) => setTimeout(resolve, 300));
    fixture.detectChanges();
    const picker = fixture.nativeElement.querySelector(
      'select[aria-label="Asset owner"]',
    ) as HTMLSelectElement;
    picker.value = owner;
    picker.dispatchEvent(new Event('change', { bubbles: true }));
    fixture.detectChanges();
    await new Promise((resolve) => setTimeout(resolve, 300));
    fixture.detectChanges();
    expect(searchStub.searchCalls.at(-1)).toMatchObject({
      ownerId: owner,
      page: 0,
      sort: 'captured_desc',
      libraryId: 'lib-1',
    });
    const clear = Array.from(
      fixture.nativeElement.querySelectorAll('button') as NodeListOf<HTMLButtonElement>,
    ).find((button) => button.textContent?.trim() === 'Clear');
    clear!.click();
    fixture.detectChanges();
    await new Promise((resolve) => setTimeout(resolve, 300));
    fixture.detectChanges();
    expect(searchStub.searchCalls.at(-1)?.ownerId).toBeUndefined();
    expect(searchStub.searchCalls.at(-1)?.page).toBe(0);
  });

  it('renders Year + Month headers from page 0 with a single sorted query, no buckets call', async () => {
    searchStub.pages = [
      {
        total: 3,
        page: 0,
        limit: 200,
        results: [
          makeResult('a', '/Lib/2026/a.dng', '2026-05-20T00:00:00.000Z'),
          makeResult('b', '/Lib/2026/b.dng', '2026-05-10T00:00:00.000Z'),
          makeResult('c', '/Lib/2026/c.dng', '2026-04-01T00:00:00.000Z'),
        ],
      },
    ];
    library.selectedSourceId.set('lib:');
    const fixture = TestBed.createComponent(TimelineViewComponent);
    fixture.detectChanges();
    await new Promise((r) => setTimeout(r, 300));
    fixture.detectChanges();

    expect(searchStub.search).toHaveBeenCalledTimes(1);
    const params = searchStub.searchCalls[0]!;
    expect(params.libraryId).toBe('lib-1');
    expect(params.pathPrefix).toBeUndefined();
    expect(params.hasCapturedAt).toBe(true);
    expect(params.sort).toBe('captured_desc');
    expect(params.page).toBe(0);

    const html = fixture.nativeElement.textContent as string;
    expect(html).toContain('2026');
    expect(html).toContain('3 photos');
    expect(html).toContain('May');
    expect(html).toContain('April');
  });

  it('renders a selection ring on the focused photo and dims a hidden photo (#3073)', async () => {
    searchStub.pages = [
      {
        total: 2,
        page: 0,
        limit: 200,
        results: [
          makeResult('a', '/Lib/2026/a.dng', '2026-05-20T00:00:00.000Z'),
          { ...makeResult('b', '/Lib/2026/b.dng', '2026-05-10T00:00:00.000Z'), hidden: true },
        ],
      },
    ];
    library.selectedSourceId.set('lib:');
    const fixture = TestBed.createComponent(TimelineViewComponent);
    fixture.detectChanges();
    await new Promise((r) => setTimeout(r, 300));
    fixture.detectChanges();

    library.focusedAssetId.set('a');
    fixture.detectChanges();

    const photos = fixture.nativeElement.querySelectorAll(
      '.timeline-photo',
    ) as NodeListOf<HTMLElement>;
    expect(photos.length).toBe(2);
    const focused = Array.from(photos).find((el) => el.getAttribute('aria-label') === 'a.dng')!;
    const hidden = Array.from(photos).find((el) => el.getAttribute('aria-label') === 'b.dng')!;

    expect(focused.classList.contains('is-selected')).toBe(true);
    expect(hidden.classList.contains('dimmed')).toBe(true);

    // The classes above only prove the template toggles `.is-selected` /
    // `.dimmed` — the bug report was that no CSS ever *renders* them (dead
    // selectors post-Tailwind-port). Assert each tile also carries the
    // Tailwind utility that actually paints the effect, gated behind a
    // `group-[...]` variant keyed off that toggled class (matching
    // asset-thumb's `.thumb-ring` pattern) — jsdom doesn't run Tailwind's
    // JIT, so this is what actually catches "the selector targets a class
    // the DOM never has."
    const ring = focused.querySelector('.thumb-ring') as HTMLElement;
    expect(ring).not.toBeNull();
    expect(ring.className).toContain('group-[.is-selected]:border-primary');
    const hiddenImg = hidden.querySelector('img') as HTMLImageElement;
    expect(hiddenImg.className).toContain('group-[.dimmed]:opacity-45');
  });

  it('badges a folded RAW+JPEG hit and carries its JPEG into the selected asset (#5849)', async () => {
    const companion = {
      id: 'jpeg-id',
      name: 'a.JPG',
      address: 'lib:2026/a.JPG',
      path: '/Lib/2026/a.JPG',
      size: 42,
      mtime: '2026-05-20T00:00:00.000Z',
      ext: 'jpg',
    };
    searchStub.pages = [
      {
        total: 1,
        page: 0,
        limit: 200,
        results: [
          {
            ...makeResult('lib:2026/a.CR3', '/Lib/2026/a.CR3', '2026-05-20T00:00:00.000Z'),
            stack: { companion },
          },
        ],
      },
    ];
    library.selectedSourceId.set('lib:');
    vi.spyOn(TestBed.inject(Router), 'navigate').mockResolvedValue(true);
    const fixture = TestBed.createComponent(TimelineViewComponent);
    fixture.detectChanges();
    await new Promise((r) => setTimeout(r, 300));
    fixture.detectChanges();

    const tile = fixture.nativeElement.querySelector('.timeline-photo') as HTMLElement;
    expect(tile.querySelector('[data-testid="stack-badge"]')?.textContent?.trim()).toBe('RAW+JPEG');

    tile.click();
    const asset = library.assets().find((a) => a.id === 'lib:2026/a.CR3');
    expect(asset?.stack).toEqual({
      companion: { id: 'lib:2026/a.JPG', name: 'a.JPG', ext: 'jpg', size: 42 },
    });
  });

  it('clears a stack the asset carried when its hit is no longer folded (#5849)', async () => {
    library.hydrateSelfHostedFsAsset('lib:2026/a.CR3', {
      stack: { companion: { id: 'lib:2026/a.JPG', name: 'a.JPG', ext: 'jpg', size: 42 } },
    });
    searchStub.pages = [
      {
        total: 1,
        page: 0,
        limit: 200,
        results: [makeResult('lib:2026/a.CR3', '/Lib/2026/a.CR3', '2026-05-20T00:00:00.000Z')],
      },
    ];
    library.selectedSourceId.set('lib:');
    vi.spyOn(TestBed.inject(Router), 'navigate').mockResolvedValue(true);
    const fixture = TestBed.createComponent(TimelineViewComponent);
    fixture.detectChanges();
    await new Promise((r) => setTimeout(r, 300));
    fixture.detectChanges();

    const tile = fixture.nativeElement.querySelector('.timeline-photo') as HTMLElement;
    expect(tile.querySelector('[data-testid="stack-badge"]')).toBeNull();

    tile.click();
    expect(library.assets().find((a) => a.id === 'lib:2026/a.CR3')?.stack).toBeUndefined();
  });

  it('loads correctly when the newest photo in scope is years old (the original bug)', async () => {
    searchStub.pages = [
      {
        total: 1,
        page: 0,
        limit: 200,
        results: [makeResult('a', '/Lib/2026/vacation/a.dng', '2018-03-15T00:00:00.000Z')],
      },
    ];
    library.selectedSourceId.set('lib:');
    const fixture = TestBed.createComponent(TimelineViewComponent);
    fixture.detectChanges();
    await new Promise((r) => setTimeout(r, 300));
    fixture.detectChanges();

    const html = fixture.nativeElement.textContent as string;
    expect(html).toContain('2018');
    expect(html).toContain('March');
    // No month-by-month walk: exactly one /api/search call surfaces the content.
    expect(searchStub.search).toHaveBeenCalledTimes(1);
  });

  it('fetches page 1 when the sentinel intersects and extends the right month group', async () => {
    searchStub.pages = [
      {
        total: 2,
        page: 0,
        limit: 200,
        results: [makeResult('a', '/Lib/2026/a.dng', '2026-05-20T00:00:00.000Z')],
      },
      {
        total: 2,
        page: 1,
        limit: 200,
        results: [makeResult('b', '/Lib/2026/b.dng', '2026-05-10T00:00:00.000Z')],
      },
    ];
    library.selectedSourceId.set('lib:');
    const fixture = TestBed.createComponent(TimelineViewComponent);
    fixture.detectChanges();
    await new Promise((r) => setTimeout(r, 300));
    fixture.detectChanges();
    await new Promise((r) => setTimeout(r, 0));
    fixture.detectChanges();
    expect(searchStub.search).toHaveBeenCalledTimes(1);

    const sentinelEl = ioObservedTargets.find((el) => !el.dataset['year']);
    expect(sentinelEl).toBeDefined();
    const sentinelCallback = ioCalls[1]!.callbacks;
    sentinelCallback(
      [{ isIntersecting: true, target: sentinelEl! } as unknown as IntersectionObserverEntry],
      {} as IntersectionObserver,
    );
    await new Promise((r) => setTimeout(r, 0));
    fixture.detectChanges();

    expect(searchStub.search).toHaveBeenCalledTimes(2);
    expect(searchStub.searchCalls[1]!.page).toBe(1);
    const html = fixture.nativeElement.textContent as string;
    expect(html).toContain('2 photos');
  });

  it('retries the same page on error without reloading everything', async () => {
    let calls = 0;
    searchStub.search = vi.fn((p: SearchParams) => {
      searchStub.searchCalls.push(p);
      calls++;
      if (calls === 1) throw new Error('network down');
      return of({
        total: 1,
        page: 0,
        limit: 200,
        results: [makeResult('a', '/Lib/2026/a.dng', '2026-05-20T00:00:00.000Z')],
      });
    });
    library.selectedSourceId.set('lib:');
    const fixture = TestBed.createComponent(TimelineViewComponent);
    fixture.detectChanges();
    await new Promise((r) => setTimeout(r, 300));
    fixture.detectChanges();
    expect(fixture.nativeElement.textContent).toContain('network down');

    fixture.componentInstance.retryPage();
    await new Promise((r) => setTimeout(r, 0));
    fixture.detectChanges();

    expect(searchStub.searchCalls).toHaveLength(2);
    expect(searchStub.searchCalls[1]!.page).toBe(0);
    expect(fixture.nativeElement.textContent).toContain('2026');
  });

  it('keeps already-loaded months on screen when a later page fails', async () => {
    let calls = 0;
    searchStub.search = vi.fn((p: SearchParams) => {
      searchStub.searchCalls.push(p);
      calls++;
      if (calls === 1) {
        return of({
          total: 2,
          page: 0,
          limit: 200,
          results: [makeResult('a', '/Lib/2026/a.dng', '2026-05-20T00:00:00.000Z')],
        });
      }
      throw new Error('network down');
    });
    library.selectedSourceId.set('lib:');
    const fixture = TestBed.createComponent(TimelineViewComponent);
    fixture.detectChanges();
    await new Promise((r) => setTimeout(r, 300));
    fixture.detectChanges();
    await new Promise((r) => setTimeout(r, 0));
    fixture.detectChanges();

    const sentinelEl = ioObservedTargets.find((el) => !el.dataset['year']);
    const sentinelCallback = ioCalls[1]!.callbacks;
    sentinelCallback(
      [{ isIntersecting: true, target: sentinelEl! } as unknown as IntersectionObserverEntry],
      {} as IntersectionObserver,
    );
    await new Promise((r) => setTimeout(r, 0));
    fixture.detectChanges();

    const html = fixture.nativeElement.textContent as string;
    // Page 0's month is still rendered — a page-1 failure must not wipe it.
    expect(html).toContain('2026');
    expect(html).toContain('network down');
  });

  it('dedupes concurrent thumb requests for the same photo', async () => {
    library.selectedSourceId.set('lib:');
    const fixture = TestBed.createComponent(TimelineViewComponent);
    fixture.detectChanges();

    let resolveThumb!: (url: string) => void;
    const fsBrowse = TestBed.inject(FilesystemBrowseService) as unknown as FsBrowseStub;
    fsBrowse.getThumbBlobUrl = vi.fn(
      () =>
        new Promise<string>((resolve) => {
          resolveThumb = resolve;
        }),
    );

    const photo = { ...makeResult('a', '/Lib/2026/a.dng', '2026-05-20T00:00:00.000Z') };
    // Simulates the real race: _fetchPage's own thumb-load loop and the
    // visibility observer's "newly visible" loop can both call _loadThumb
    // for the same photo before the first request resolves.
    const comp = fixture.componentInstance as unknown as {
      _loadThumb(p: typeof photo & { thumbUrl: string | null }, monthKey: string): Promise<void>;
    };
    const p1 = comp._loadThumb({ ...photo, thumbUrl: null }, '2026-5');
    const p2 = comp._loadThumb({ ...photo, thumbUrl: null }, '2026-5');
    resolveThumb('blob:one');
    await p1;
    await p2;

    expect(fsBrowse.getThumbBlobUrl).toHaveBeenCalledTimes(1);
  });

  // The regression that motivated #2219: a full page used to issue one thumb
  // request per row all at once. Against the HTTP/1.1 Self Hosted API that
  // saturated the browser's 6-connection budget and starved every other
  // /api/* call. Asserted at the component (not just the queue) because the
  // defect was in how `_fetchPage` drove the loader, not in the loader.
  it('bounds in-flight thumb requests for a full 200-row page', async () => {
    let live = 0;
    let peak = 0;
    const settle: Array<() => void> = [];
    const fsBrowse = TestBed.inject(FilesystemBrowseService) as unknown as FsBrowseStub;
    fsBrowse.getThumbBlobUrl = vi.fn(() => {
      live++;
      peak = Math.max(peak, live);
      return new Promise<string>((resolve) => {
        settle.push(() => {
          live--;
          resolve('blob:fake');
        });
      });
    });

    searchStub.pages = [
      {
        total: 200,
        page: 0,
        limit: 200,
        results: Array.from({ length: 200 }, (_, i) =>
          makeResult(`a${i}`, `/Lib/2026/a${i}.dng`, '2026-05-20T00:00:00.000Z'),
        ),
      },
    ];
    library.selectedSourceId.set('lib:');
    const fixture = TestBed.createComponent(TimelineViewComponent);
    fixture.detectChanges();
    await new Promise((r) => setTimeout(r, 300));
    fixture.detectChanges();

    expect(peak).toBe(MAX_CONCURRENT_THUMB_LOADS);

    // And the queue keeps draining as requests settle — a bound, not a cap
    // that silently drops the rest of the page.
    for (let round = 0; round < 5; round++) {
      for (const done of settle.splice(0, settle.length)) done();
      await new Promise((r) => setTimeout(r, 0));
    }
    expect(fsBrowse.getThumbBlobUrl.mock.calls.length).toBeGreaterThan(MAX_CONCURRENT_THUMB_LOADS);
    expect(peak).toBe(MAX_CONCURRENT_THUMB_LOADS);
  });

  it('wires both observers against the live #scrollContainer, not a stale ref', async () => {
    searchStub.pages = [
      {
        total: 1,
        page: 0,
        limit: 200,
        results: [makeResult('a', '/Lib/2026/a.dng', '2026-05-20T00:00:00.000Z')],
      },
    ];
    library.selectedSourceId.set('lib:');
    const fixture = TestBed.createComponent(TimelineViewComponent);
    fixture.detectChanges();
    await new Promise((r) => setTimeout(r, 300));
    fixture.detectChanges();
    await new Promise((r) => setTimeout(r, 0));
    fixture.detectChanges();

    expect(ioCalls.length).toBeGreaterThanOrEqual(2);
    const liveRoot = fixture.nativeElement.querySelector('.timeline-scroll') as HTMLElement;
    expect(liveRoot).not.toBeNull();
    for (const call of ioCalls) {
      expect(call.root).toBe(liveRoot);
    }
    const monthTargets = ioObservedTargets.filter((el) => el.dataset['year']);
    expect(monthTargets.length).toBeGreaterThanOrEqual(1);
    for (const el of monthTargets) {
      expect(liveRoot.contains(el)).toBe(true);
    }
  });

  it('resets and refetches page 0 when a filter signal changes (debounced)', async () => {
    searchStub.pages = [
      {
        total: 1,
        page: 0,
        limit: 200,
        results: [makeResult('a', '/Lib/2026/a.dng', '2026-05-20T00:00:00.000Z')],
      },
    ];
    library.selectedSourceId.set('lib:');
    const fixture = TestBed.createComponent(TimelineViewComponent);
    fixture.detectChanges();
    await new Promise((r) => setTimeout(r, 300));
    expect(searchStub.search).toHaveBeenCalledTimes(1);

    timeline.setMinRating(4);
    fixture.detectChanges();
    await new Promise((r) => setTimeout(r, 300));
    expect(searchStub.search).toHaveBeenCalledTimes(2);
    const last = searchStub.searchCalls[1]!;
    expect(last.rating).toBe(4);
    expect(last.page).toBe(0);
  });
});
