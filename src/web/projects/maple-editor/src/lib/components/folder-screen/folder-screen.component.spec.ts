import { signal } from '@angular/core';
import { provideHttpClient } from '@angular/common/http';
import { provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed, type ComponentFixture } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { LayoutService, type MapleLayout } from '@maple-ui';
import { STORAGE_KEYS } from '@maple-ui/util';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { PERSISTED_BATCH_SYNC } from '../../editor/copy-paste/persisted-batch-sync';
import type { Asset } from '../../models/asset';
import { provideFolderScreen } from '../../shells/browse-shell/browse-screen';
import { BrowseShellComponent } from '../../shells/browse-shell/browse-shell.component';
import { LibraryStateService } from '../../state/library-state.service';
import { LibraryStore } from '../../state/library-store.service';
import { provideHostedWorkspace } from '../../workspace/hosted-workspace.providers';

const photo = (id: string, day: number, extra: Partial<Asset> = {}): Asset =>
  ({
    id,
    filename: `${id}.dng`,
    folderId: 'trip',
    aspectRatio: 1.5,
    flag: 'unflagged',
    rating: 0,
    colorLabel: 'none',
    thumbnailGradient: '',
    size: 1_000_000,
    capturedAt: `2026-03-0${day}T10:00:00`,
    ...extra,
  }) as unknown as Asset;

describe('the Transit 5.4 folder screen', () => {
  let fixture: ComponentFixture<BrowseShellComponent>;
  let state: LibraryStateService;
  const layout = signal<MapleLayout>('desktop');
  const page = () => fixture.nativeElement as HTMLElement;
  const text = (selector: string) => page().querySelector(selector)?.textContent?.trim();
  const button = (name: string) =>
    [...page().querySelectorAll('button')].find(
      (b) => (b.getAttribute('aria-label') ?? b.textContent?.trim()) === name,
    )!;
  const render = () => {
    TestBed.tick();
    fixture.detectChanges();
  };

  beforeEach(async () => {
    for (const key of Object.values(STORAGE_KEYS)) localStorage.removeItem(key);
    const observer = class {
      observe(): void {}
      unobserve(): void {}
      disconnect(): void {}
    };
    vi.stubGlobal('ResizeObserver', observer);
    vi.stubGlobal('IntersectionObserver', observer);
    layout.set('desktop');
    await TestBed.configureTestingModule({
      imports: [BrowseShellComponent],
      providers: [
        provideRouter([]),
        provideHttpClient(),
        provideHttpClientTesting(),
        provideHostedWorkspace(),
        provideFolderScreen(),
        {
          provide: PERSISTED_BATCH_SYNC,
          useValue: {
            progress: signal(null),
            lastSummary: signal(null),
            error: signal(null),
            remaining: signal([]),
            needsReconnect: signal(false),
          },
        },
        { provide: LayoutService, useValue: { layout } },
      ],
    }).compileComponents();
    state = TestBed.inject(LibraryStateService);
    const store = TestBed.inject(LibraryStore);
    store.sidebarTree.set([
      {
        id: 'folders',
        label: 'Folders',
        kind: 'section',
        children: [
          {
            id: 'photos',
            label: 'Photos',
            kind: 'folder',
            children: [{ id: 'trip', label: 'Lisbon in March', kind: 'folder', children: [] }],
          },
        ],
      },
    ] as never);
    store.assets.set([photo('one', 7, { flag: 'pick' }), photo('two', 8)]);
    state.selectedSourceId.set('trip');
    fixture = TestBed.createComponent(BrowseShellComponent);
    render();
  });

  afterEach(() => {
    fixture.destroy();
    vi.unstubAllGlobals();
  });

  it('names the folder, sums it up and shows the path to it', () => {
    expect(text('h1')).toBe('Lisbon in March');
    expect(text('app-folder-head .summary')).toBe('2 photos · 2 MB · 7–8 Mar');
    expect([...page().querySelectorAll('.crumb')].map((c) => c.textContent?.trim())).toEqual([
      'Photos',
      'Lisbon in March',
    ]);
    expect(state.folderOpen()['photos']).toBe(true);
  });

  it('goes up from the path line', () => {
    page().querySelector<HTMLButtonElement>('button.crumb')!.click();
    render();
    expect(state.selectedSourceId()).toBe('photos');
  });

  it('filters by name, says when nothing matches, and starts fresh in another folder', () => {
    const field = page().querySelector<HTMLInputElement>('app-folder-head input')!;
    field.value = 'zzz';
    field.dispatchEvent(new Event('input'));
    render();
    expect(text('.message')).toContain('Nothing here matches zzz');
    expect(text('app-folder-head .summary')).toBe('No match in 2 photos');
    button('Clear the filter').click();
    render();
    expect(page().querySelector('.message')).toBeNull();

    state.searchQuery.set('one');
    state.selectedSourceId.set('photos');
    render();
    expect(state.searchQuery()).toBe('');
  });

  it('says so when a folder has no photos of its own', () => {
    TestBed.inject(LibraryStore).assets.set([]);
    render();
    expect(text('.message')).toBe('This folder has no photos of its own.');
  });

  it('rates, picks and lets go of the selected photos from the bar', () => {
    expect(page().querySelector('[aria-label="Selected photos"]')).toBeNull();
    button('Select').click();
    state.selectMany(['one', 'two'] as never);
    render();
    expect(text('app-folder-selection-bar .count')).toBe('2 selected');

    button('Pick').click();
    render();
    expect(state.assets().map((a) => a.flag)).toEqual(['pick', 'pick']);
    expect(button('Pick').getAttribute('aria-pressed')).toBe('true');

    button('Rate').click();
    render();
    [...document.querySelectorAll<HTMLElement>('[cdkMenuItem]')]
      .find((row) => row.textContent?.trim() === '4 stars')!
      .click();
    expect(state.assets().map((a) => a.rating)).toEqual([4, 4]);

    button('Done').click();
    render();
    expect(state.isSelecting()).toBe(false);
    expect(page().querySelector('[aria-label="Selected photos"]')).toBeNull();
  });

  it('keeps the choice made in More', () => {
    button('More').click();
    render();
    const more = fixture.debugElement.query((el) => el.name === 'app-folder-more');
    more.componentInstance.choose(JSON.stringify({ kind: 'filter', filter: 'picks' }));
    render();
    expect(state.assetsInSelectedFolder().map((a) => a.id)).toEqual(['one']);
    expect(localStorage.getItem(STORAGE_KEYS.FILTER)).toContain('picks');
  });

  it('swaps the folder tree for the source list on a phone', () => {
    expect(page().querySelector('[data-testid="source-sidebar"]')).not.toBeNull();
    button('Hide folders').click();
    render();
    expect(page().querySelector('[data-testid="source-sidebar"]')).toBeNull();

    layout.set('phone');
    render();
    button('Open sources').click();
    render();
    expect(page().querySelector('[data-testid="source-picker-drawer"]')).not.toBeNull();
  });
});
