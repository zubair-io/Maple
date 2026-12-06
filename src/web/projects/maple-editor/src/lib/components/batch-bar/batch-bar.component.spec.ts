// BatchBarComponent (#6433) — when the floating batch bar shows, the count
// it owns, and that its rating / flag / clear controls act on every
// selected photo.

import { TestBed } from '@angular/core/testing';
import { signal } from '@angular/core';
import { describe, it, expect, beforeEach, vi } from 'vitest';

import { BatchBarComponent, showsBatchBar } from './batch-bar.component';
import { LibraryStateService } from '../../state/library-state.service';
import type { Asset, AssetId } from '../../models/asset';

function asset(id: string, rating: number, flag: Asset['flag']): Asset {
  return { id, filename: id, rating, flag } as unknown as Asset;
}

describe('showsBatchBar', () => {
  it('needs two photos, or one while Select mode is on', () => {
    expect(showsBatchBar(0, true)).toBe(false);
    expect(showsBatchBar(1, false)).toBe(false);
    expect(showsBatchBar(1, true)).toBe(true);
    expect(showsBatchBar(2, false)).toBe(true);
  });
});

describe('BatchBarComponent', () => {
  const selected = signal<Set<AssetId>>(new Set());
  const selecting = signal(false);
  const assets = signal<Asset[]>([]);
  const state = {
    selectedAssetIds: selected,
    isSelecting: selecting,
    assetsInSelectedFolder: assets,
    setRating: vi.fn(),
    setFlag: vi.fn(),
    clearSelection: vi.fn(() => selected.set(new Set())),
    toggleSelectMode: vi.fn(() => selecting.update((v) => !v)),
  };

  function render() {
    const fixture = TestBed.createComponent(BatchBarComponent);
    fixture.detectChanges();
    return fixture;
  }

  function bar(fixture: ReturnType<typeof render>): HTMLElement | null {
    return (fixture.nativeElement as HTMLElement).querySelector('[role="toolbar"]');
  }

  beforeEach(() => {
    vi.clearAllMocks();
    selected.set(new Set());
    selecting.set(false);
    assets.set([asset('a', 3, 'pick'), asset('b', 3, 'pick'), asset('c', 1, 'unflagged')]);
    TestBed.configureTestingModule({
      imports: [BatchBarComponent],
      providers: [{ provide: LibraryStateService, useValue: state }],
    });
  });

  it('stays away for a single photo opened with a plain click', () => {
    selected.set(new Set(['a']));
    expect(bar(render())).toBeNull();
  });

  it('shows the batch with its count once Select mode has a photo', () => {
    selecting.set(true);
    selected.set(new Set(['a', 'b']));
    const el = bar(render())!;
    expect(el.getAttribute('aria-label')).toBe('Batch: 2 selected');
    expect(el.textContent).toContain('2 selected');
  });

  it('shows the shared rating and flag, and none when they differ', () => {
    selected.set(new Set(['a', 'b']));
    const fixture = render();
    expect(fixture.componentInstance.commonRating()).toBe(3);
    expect(fixture.componentInstance.commonFlag()).toBe('pick');

    selected.set(new Set(['a', 'c']));
    expect(fixture.componentInstance.commonRating()).toBe(0);
    expect(fixture.componentInstance.commonFlag()).toBe('none');
  });

  it('rates and flags every selected photo', () => {
    selected.set(new Set(['a', 'c']));
    const fixture = render();
    const stars = bar(fixture)!.querySelectorAll<HTMLButtonElement>('button.star');
    stars[3].click();
    expect(state.setRating).toHaveBeenCalledWith('a', 4);
    expect(state.setRating).toHaveBeenCalledWith('c', 4);

    bar(fixture)!.querySelector<HTMLButtonElement>('button[aria-label="Reject"]')!.click();
    expect(state.setFlag).toHaveBeenCalledWith('a', 'reject');
    expect(state.setFlag).toHaveBeenCalledWith('c', 'reject');
  });

  it('clears the selection and leaves Select mode from ✕', () => {
    selecting.set(true);
    selected.set(new Set(['a']));
    const fixture = render();
    bar(fixture)!.querySelector<HTMLButtonElement>('button[aria-label="Clear selection"]')!.click();
    fixture.detectChanges();
    expect(state.clearSelection).toHaveBeenCalled();
    expect(selecting()).toBe(false);
    expect(bar(fixture)).toBeNull();
  });
});
