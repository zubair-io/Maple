// Batch bar (#6433) — the floating bar at the bottom centre of the browse
// grid while a batch of photos is selected: how many are selected, a star
// rating and Pick / Reject for all of them at once, and ✕ to clear the
// selection and leave Select mode. Matches the Transit reference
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
import type { Flag } from '../../models/asset';
import { LibraryStateService } from '../../state/library-state.service';
import { SelectedPhotos } from './selected-photos.service';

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
  private readonly photos = inject(SelectedPhotos);

  readonly count = this.photos.count;
  readonly shown = computed(() => showsBatchBar(this.count(), this.state.isSelecting()));

  readonly stars = [1, 2, 3, 4, 5] as const;
  readonly commonRating = this.photos.commonRating;
  readonly commonFlag = this.photos.commonFlag;

  /** A star sets that rating on every selected photo; the shared rating's
   * own star steps it down one, as the single-photo rating control does. */
  rate(star: number): void {
    this.photos.setRating(star === this.commonRating() ? star - 1 : star);
  }

  applyFlag(flag: Flag): void {
    this.photos.setFlag(flag);
  }

  clear(): void {
    this.photos.clear();
  }
}
