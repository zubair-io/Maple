// Batch bar (#6433) — the floating bar at the bottom centre of the browse
// grid while a batch of photos is selected: how many are selected, a star
// rating and Pick / Reject for all of them at once, and ✕ to clear the
// selection and leave Select mode. Matches the Airport reference
// 3-desktop-batch-selection.
//
// It shows for a real batch only: two or more photos, or any photo while
// Select mode is on. A plain click on a photo also selects it (so Preview
// knows which one to open), and that single leftover selection must not
// bring the bar up on return to the grid.
//
// The bar owns the "N selected" count while it shows; the grid toolbar
// goes back to the folder's totals (see `AssetGridComponent.countLabel`),
// so the count appears exactly once on screen.

import { ChangeDetectionStrategy, Component, computed, inject } from '@angular/core';
import { MuiButtonComponent, MuiIconComponent } from '@maple-ui';
import type { Asset, Flag } from '../../models/asset';
import { LibraryStateService } from '../../state/library-state.service';

/** True when `count` selected photos make a batch worth the bar. */
export function showsBatchBar(count: number, selecting: boolean): boolean {
  return count > 1 || (count > 0 && selecting);
}

@Component({
  selector: 'maple-batch-bar',
  standalone: true,
  imports: [MuiButtonComponent, MuiIconComponent],
  templateUrl: './batch-bar.component.html',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class BatchBarComponent {
  private readonly state = inject(LibraryStateService);

  readonly count = computed(() => this.state.selectedAssetIds().size);
  readonly shown = computed(() => {
    const count = this.count();
    return count > 0 && showsBatchBar(count, this.state.isSelecting());
  });

  readonly stars = [1, 2, 3, 4, 5] as const;

  /** Every selected photo, read from the unfiltered collection: a search or
   * cull filter can hide selected photos, and the actions below still change
   * them, so what the bar shows must include them too. */
  private readonly selectedAssets = computed(() => {
    const ids = this.state.selectedAssetIds();
    return this.state.assets().filter((a) => ids.has(a.id));
  });

  /** The rating every selected photo shares, or null when they differ. */
  readonly commonRating = computed(() => this.shared((a) => a.rating));

  /** The flag every selected photo shares, or null when they differ. Mixed
   * is kept apart from unflagged so Unflag still acts on a mixed batch. */
  readonly commonFlag = computed(() => this.shared((a) => a.flag));

  private shared<T>(read: (a: Asset) => T): T | null {
    const values = new Set(this.selectedAssets().map(read));
    return values.size === 1 ? [...values][0] : null;
  }

  /** A star sets that rating on every selected photo; the shared rating's
   * own star steps it down one, as the single-photo rating control does. */
  rate(star: number): void {
    const rating = star === this.commonRating() ? star - 1 : star;
    for (const id of this.state.selectedAssetIds()) this.state.setRating(id, rating);
  }

  /** Always applies, even when the batch already shares this flag. */
  applyFlag(flag: Flag): void {
    for (const id of this.state.selectedAssetIds()) this.state.setFlag(id, flag);
  }

  /** ✕: drop the selection and leave Select mode, as Escape does. */
  clear(): void {
    this.state.clearSelection();
    if (this.state.isSelecting()) this.state.toggleSelectMode();
  }
}
