// asset-grid-host.spec.ts — what a host may change about the grid: who opens
// a photo (`ASSET_OPEN_HANDLER`) and how much toolbar it shows (`toolbar`).
// Without either, the grid opens Preview and draws its full toolbar.

import { Injectable, signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { Router } from '@angular/router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { STORAGE_KEYS, TypedStorage } from '@maple-ui/util';

import { AssetGridComponent, type AssetGridToolbarMode } from './asset-grid.component';
import { ASSET_OPEN_HANDLER, provideAssetOpenHandler } from './asset-open-handler';
import { provideAssetContextMenu } from './asset-context-menu';
import { LibraryStateService } from '../../state/library-state.service';
import type { CullFilter } from '../../state/browse-preferences.service';
import type { Asset, AssetId } from '../../models/asset';

function photo(id: string): Asset {
  return { id: id as AssetId, filename: `${id}.jpg`, aspectRatio: 1.5 } as Asset;
}

const plainClick = { metaKey: false, ctrlKey: false, shiftKey: false } as MouseEvent;

@Injectable({ providedIn: 'root' })
class HostCards {
  readonly opened: Asset[] = [];
  claims = true;
}

describe('AssetGridComponent — a host may handle a photo open', () => {
  let selectAsset: ReturnType<typeof vi.fn>;
  let navigate: ReturnType<typeof vi.fn>;

  function grid(...providers: unknown[]): AssetGridComponent {
    selectAsset = vi.fn();
    navigate = vi.fn();
    TestBed.configureTestingModule({
      providers: [
        {
          provide: LibraryStateService,
          useValue: {
            isSelecting: () => false,
            selectAsset,
            selectedSourceId: () => 'lib:2026',
          },
        },
        { provide: Router, useValue: { navigate } },
        ...(providers as never[]),
      ],
    });
    return TestBed.runInInjectionContext(() => new AssetGridComponent());
  }

  const hostHandler = provideAssetOpenHandler(() => {
    const cards = TestBed.inject(HostCards);
    return (asset) => {
      cards.opened.push(asset);
      return cards.claims;
    };
  });

  it('has no handler unless a host provides one', () => {
    grid();
    expect(TestBed.inject(ASSET_OPEN_HANDLER)).toBeNull();
  });

  it('lets a host claim the open: the photo is selected and Preview is not opened', () => {
    const component = grid(hostHandler);
    const asset = photo('lib:2026/a1');

    component.onThumbClick(asset, plainClick);

    expect(selectAsset).toHaveBeenCalledWith(asset.id, false, false);
    expect(TestBed.inject(HostCards).opened).toEqual([asset]);
    expect(navigate).not.toHaveBeenCalled();
  });

  it('opens Preview when the host declines', () => {
    const component = grid(hostHandler);
    TestBed.inject(HostCards).claims = false;

    component.onThumbClick(photo('lib:2026/a1'), plainClick);

    expect(navigate).toHaveBeenCalledWith(['/view', 'lib', '2026', 'a1']);
  });

  it('does not offer a selection gesture to the host', () => {
    const component = grid(hostHandler);

    component.onThumbClick(photo('lib:2026/a1'), { ...plainClick, metaKey: true } as MouseEvent);
    component.onThumbClick(photo('lib:2026/a2'), { ...plainClick, shiftKey: true } as MouseEvent);

    expect(TestBed.inject(HostCards).opened).toEqual([]);
    expect(navigate).not.toHaveBeenCalled();
  });
});

describe('AssetGridComponent — a host may give photos a right-click menu', () => {
  function grid(selected: readonly string[], ...providers: unknown[]) {
    const selectAsset = vi.fn();
    TestBed.configureTestingModule({
      providers: [
        {
          provide: LibraryStateService,
          useValue: { selectAsset, selectedAssetIds: () => new Set(selected) },
        },
        { provide: Router, useValue: { navigate: vi.fn() } },
        ...(providers as never[]),
      ],
    });
    return {
      component: TestBed.runInInjectionContext(() => new AssetGridComponent()),
      selectAsset,
    };
  }

  const ran: [AssetId, string][] = [];
  const hostMenu = provideAssetContextMenu(() => ({
    entries: () => [{ id: 'open', label: 'Open' }],
    run: (asset, id) => ran.push([asset.id, id]),
  }));
  const rightClick = () =>
    ({ clientX: 40, clientY: 60, preventDefault: vi.fn() }) as unknown as MouseEvent;

  beforeEach(() => (ran.length = 0));

  it('leaves the browser menu alone without a host menu', () => {
    const { component, selectAsset } = grid([]);
    const event = rightClick();
    component.tileMenu.open(photo('lib:2026/a1'), event);
    expect(event.preventDefault).not.toHaveBeenCalled();
    expect(selectAsset).not.toHaveBeenCalled();
  });

  it('opens the host menu at the pointer and selects the photo', () => {
    const { component, selectAsset } = grid([], hostMenu);
    const event = rightClick();
    component.tileMenu.open(photo('lib:2026/a1'), event);
    expect(event.preventDefault).toHaveBeenCalled();
    expect(selectAsset).toHaveBeenCalledWith('lib:2026/a1');

    component.tileMenu.run('open');
    expect(ran).toEqual([['lib:2026/a1', 'open']]);
  });

  function tileWithCell() {
    const tile = document.createElement('div');
    const cell = document.createElement('button');
    const image = document.createElement('img');
    cell.append(image);
    tile.append(cell);
    const menu = document.createElement('div');
    menu.className = 'mui-context-menu';
    const row = document.createElement('button');
    menu.append(row);
    const slider = document.createElement('input');
    slider.type = 'range';
    document.body.append(tile, menu, slider);
    const event = {
      target: image,
      currentTarget: tile,
      clientX: 40,
      clientY: 60,
      preventDefault: vi.fn(),
    } as unknown as MouseEvent;
    return {
      cell,
      row,
      slider,
      event,
      remove: () => [tile, menu, slider].forEach((e) => e.remove()),
    };
  }

  it('gives focus back to the right-clicked tile on Escape inside the menu', () => {
    const { component } = grid([], hostMenu);
    const dom = tileWithCell();
    try {
      component.tileMenu.open(photo('lib:2026/a1'), dom.event);
      dom.row.focus();
      component.tileMenu.close();
      expect(document.activeElement).toBe(dom.cell);
    } finally {
      dom.remove();
    }
  });

  it('gives focus back to the tile when focus was lost', () => {
    const { component } = grid([], hostMenu);
    const dom = tileWithCell();
    try {
      component.tileMenu.open(photo('lib:2026/a1'), dom.event);
      (document.activeElement as HTMLElement | null)?.blur();
      component.tileMenu.close();
      expect(document.activeElement).toBe(dom.cell);
    } finally {
      dom.remove();
    }
  });

  it('leaves focus on a control clicked outside the menu', () => {
    const { component } = grid([], hostMenu);
    const dom = tileWithCell();
    try {
      component.tileMenu.open(photo('lib:2026/a1'), dom.event);
      dom.slider.focus();
      component.tileMenu.close();
      expect(document.activeElement).toBe(dom.slider);
    } finally {
      dom.remove();
    }
  });

  it('opens a new menu at the new pointer on a right-click on another photo', () => {
    const { component } = grid([], hostMenu);
    const dom = tileWithCell();
    const other = document.createElement('button');
    document.body.append(other);
    try {
      component.tileMenu.open(photo('lib:2026/a1'), dom.event);
      const first = component.tileMenu.shown();
      dom.row.focus();
      // The overlay sees the second right-click as a click outside and
      // closes the first menu before the photo opens its own.
      component.tileMenu.close();
      const second = {
        target: other,
        currentTarget: other,
        clientX: 300,
        clientY: 200,
        preventDefault: vi.fn(),
      } as unknown as MouseEvent;
      component.tileMenu.open(photo('lib:2026/a2'), second);

      const shown = component.tileMenu.shown();
      // A different open, so the view keyed by it is built again at the new pointer.
      expect(shown).not.toBe(first);
      expect([shown?.asset.id, shown?.x, shown?.y]).toEqual(['lib:2026/a2', 300, 200]);

      // Escape now gives focus to the second photo.
      dom.row.focus();
      component.tileMenu.close();
      expect(document.activeElement).toBe(other);
    } finally {
      dom.remove();
      other.remove();
    }
  });

  it('leaves the browser menu to a rename field or other text inside the tile', () => {
    const { component, selectAsset } = grid([], hostMenu);
    const tile = document.createElement('div');
    const field = document.createElement('input');
    const textarea = document.createElement('textarea');
    const editable = document.createElement('div');
    editable.setAttribute('contenteditable', 'true');
    const text = document.createElement('span');
    editable.append(text);
    tile.append(field, textarea, editable);
    document.body.append(tile);
    try {
      for (const target of [field, textarea, text]) {
        field.focus();
        const event = {
          target,
          currentTarget: tile,
          clientX: 40,
          clientY: 60,
          preventDefault: vi.fn(),
        } as unknown as MouseEvent;
        component.tileMenu.open(photo('lib:2026/a1'), event);
        expect(event.preventDefault).not.toHaveBeenCalled();
      }
      expect(component.tileMenu.shown()).toBeNull();
      expect(selectAsset).not.toHaveBeenCalled();
      // The rename keeps focus.
      expect(document.activeElement).toBe(field);
    } finally {
      tile.remove();
    }
  });

  it('keeps a selection that already holds the photo', () => {
    const { component, selectAsset } = grid(['lib:2026/a1', 'lib:2026/a2'], hostMenu);
    component.tileMenu.open(photo('lib:2026/a1'), rightClick());
    expect(selectAsset).not.toHaveBeenCalled();
  });
});

describe('AssetGridComponent — toolbar modes', () => {
  let fixture: ComponentFixture<AssetGridComponent>;
  const filter = signal<CullFilter>('all');

  beforeEach(() => {
    filter.set('all');
    vi.spyOn(TypedStorage, 'set').mockImplementation(() => {});
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe = vi.fn();
        disconnect = vi.fn();
      },
    );
    TestBed.configureTestingModule({
      providers: [
        {
          provide: LibraryStateService,
          useValue: {
            currentFolder: () => undefined,
            selectedSourceLabel: () => 'Trip',
            thumbSize: () => 140,
            sort: () => 'date',
            filter,
            searchQuery: () => '',
            selectedTotalCount: () => 0,
            foldersInSelectedFolder: () => [],
            assetsInSelectedFolder: () => [photo('a1'), photo('a2')],
            searchMatchedAssetsInSelectedFolder: () => [photo('a1'), photo('a2')],
            selectedAssetIds: () => new Set<AssetId>(),
            selectedFolderIds: () => new Set<string>(),
            isSelecting: () => false,
            backendLoading: () => false,
            backendError: () => undefined,
            selectedSourceId: () => 'lib:trip',
            ensureThumbnailUrl: vi.fn(),
            cancelQueuedThumbnail: vi.fn(),
            rankThumbnails: vi.fn(),
            thumbnailFailed: () => false,
            subscribeThumbUrl: () => () => {},
          },
        },
        { provide: Router, useValue: { navigate: vi.fn() } },
      ],
    });
    fixture = TestBed.createComponent(AssetGridComponent);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  function render(mode?: AssetGridToolbarMode): HTMLElement {
    if (mode) fixture.componentRef.setInput('toolbar', mode);
    fixture.detectChanges();
    return fixture.nativeElement as HTMLElement;
  }

  const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, ' ').trim() ?? '';
  const labels = (el: HTMLElement) =>
    Array.from(el.querySelectorAll('button')).map((b) => b.getAttribute('aria-label'));

  it('draws the full toolbar by default', () => {
    const el = render();
    const toolbar = el.firstElementChild as HTMLElement;

    expect(text(toolbar)).toBe('Library›Trip Date All 2 photos');
    expect(toolbar.querySelector('input[type="range"]')).not.toBeNull();
    expect(labels(toolbar)).toEqual(['Sort: Date', 'Filter: All']);
    expect(toolbar.querySelectorAll('.icon-only')).toHaveLength(0);
    expect(toolbar.querySelector('[role="status"]')).not.toBeNull();
    expect(el.querySelector('.asset-grid-toolbar-compact')).toBeNull();
  });

  it('collapses to icon buttons and the bare count in compact mode', () => {
    const el = render('compact');
    const toolbar = el.querySelector('.asset-grid-toolbar-compact') as HTMLElement;

    expect(toolbar).toBe(el.firstElementChild);
    expect(el.querySelector('input[type="range"]')).toBeNull();
    expect(text(toolbar)).not.toContain('Library');
    expect(labels(toolbar)).toEqual(['Sort: Date', 'Filter: All']);
    expect(toolbar.querySelectorAll('button.icon-only')).toHaveLength(2);
    const count = toolbar.querySelector('[aria-hidden="true"][title]') as HTMLElement;
    expect(text(count)).toBe('2');
    expect(count.getAttribute('title')).toBe('2 photos');
    expect(text(toolbar.querySelector('.sr-only:not([role])'))).toBe('2 photos');
    expect(toolbar.querySelector('[role="status"]')).not.toBeNull();
  });

  it('keeps sort and filter working in compact mode', () => {
    const el = render('compact');
    const filterButton = el.querySelector('button[aria-label="Filter: All"]') as HTMLButtonElement;

    filterButton.click();

    expect(filter()).toBe('picks');
    expect(TypedStorage.set).toHaveBeenCalledWith(STORAGE_KEYS.FILTER, 'picks');
  });

  it('leaves the toolbar out when hidden, but keeps the filter status announcer', () => {
    const el = render('hidden');

    expect(el.querySelector('mui-button')).toBeNull();
    expect(el.querySelector('input[type="range"]')).toBeNull();
    expect(el.firstElementChild?.getAttribute('role')).toBe('status');
  });

  it('returns to the full toolbar when the host widens the grid again', () => {
    render('compact');
    const el = render('full');

    expect(el.querySelector('.asset-grid-toolbar-compact')).toBeNull();
    expect(el.querySelector('input[type="range"]')).not.toBeNull();
  });
});
