import { Injectable, computed, inject } from '@angular/core';
import type { Asset, Flag } from '../../models/asset';
import { LibraryStateService } from '../../state/library-state.service';

/** The selected photos as one thing to rate, flag or let go of. */
@Injectable({ providedIn: 'root' })
export class SelectedPhotos {
  private readonly state = inject(LibraryStateService);

  readonly count = computed(() => this.state.selectedAssetIds().size);

  /** Every selected photo, read from the unfiltered collection: a search or
   * cull filter can hide selected photos, and the actions below still change
   * them, so what a bar shows must include them too. */
  private readonly photos = computed(() => {
    const ids = this.state.selectedAssetIds();
    return this.state.assets().filter((a) => ids.has(a.id));
  });

  /** The rating every selected photo shares, or null when they differ. */
  readonly commonRating = computed(() => this.shared((a) => a.rating));

  /** The flag every selected photo shares, or null when they differ. Mixed
   * is kept apart from unflagged so Unflag still acts on a mixed batch. */
  readonly commonFlag = computed(() => this.shared((a) => a.flag));

  private shared<T>(read: (a: Asset) => T): T | null {
    const values = new Set(this.photos().map(read));
    return values.size === 1 ? [...values][0] : null;
  }

  setRating(rating: number): void {
    for (const id of this.state.selectedAssetIds()) this.state.setRating(id, rating);
  }

  /** Always applies, even when the photos already share this flag. */
  setFlag(flag: Flag): void {
    for (const id of this.state.selectedAssetIds()) this.state.setFlag(id, flag);
  }

  /** Drop the selection and leave Select mode, as Escape does. */
  clear(): void {
    this.state.clearSelection();
    if (this.state.isSelecting()) this.state.toggleSelectMode();
  }
}
