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
import { MuiButtonComponent, MuiRatingFlagsComponent } from '@maple-ui';
import type { MuiRatingFlagState } from '@maple-ui';
import type { Flag } from '../../models/asset';
import { LibraryStateService } from '../../state/library-state.service';

/** True when `count` selected photos make a batch worth the bar. */
export function showsBatchBar(count: number, selecting: boolean): boolean {
  return count > 1 || (count > 0 && selecting);
}

@Component({
  selector: 'maple-batch-bar',
  standalone: true,
  imports: [MuiButtonComponent, MuiRatingFlagsComponent],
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

  private readonly selectedAssets = computed(() => {
    const ids = this.state.selectedAssetIds();
    return this.state.assetsInSelectedFolder().filter((a) => ids.has(a.id));
  });

  /** The rating every selected photo shares, else 0 (mixed or unrated). */
  readonly commonRating = computed(() => {
    const assets = this.selectedAssets();
    const first = assets[0]?.rating ?? 0;
    return assets.every((a) => a.rating === first) ? first : 0;
  });

  /** The flag every selected photo shares, else none (mixed or unflagged). */
  readonly commonFlag = computed<MuiRatingFlagState>(() => {
    const assets = this.selectedAssets();
    const first = assets[0]?.flag ?? 'unflagged';
    const shared = assets.every((a) => a.flag === first) ? first : 'unflagged';
    return shared === 'unflagged' ? 'none' : shared;
  });

  applyRating(rating: number): void {
    for (const id of this.state.selectedAssetIds()) this.state.setRating(id, rating);
  }

  applyFlag(flag: MuiRatingFlagState): void {
    const value: Flag = flag === 'none' ? 'unflagged' : flag;
    for (const id of this.state.selectedAssetIds()) this.state.setFlag(id, value);
  }

  /** ✕: drop the selection and leave Select mode, as Escape does. */
  clear(): void {
    this.state.clearSelection();
    if (this.state.isSelecting()) this.state.toggleSelectMode();
  }
}
