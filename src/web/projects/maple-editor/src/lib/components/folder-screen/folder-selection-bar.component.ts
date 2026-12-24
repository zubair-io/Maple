import {
  ChangeDetectionStrategy,
  Component,
  computed,
  inject,
  output,
  signal,
} from '@angular/core';
import { MuiContextMenuComponent, MuiIconComponent, type MuiContextMenuEntry } from '@maple-ui';
import { LibraryStateService } from '../../state/library-state.service';
import { showsBatchBar } from '../batch-bar/batch-bar.component';
import { SelectedPhotos } from '../batch-bar/selected-photos.service';

const RATINGS = ['No stars', '1 star', '2 stars', '3 stars', '4 stars', '5 stars'];

/** Floats over the foot of the photos while some are checked: how many, their
 * stars, a pick flag, Export and Done. More holds what else they can do. */
@Component({
  selector: 'app-folder-selection-bar',
  standalone: true,
  imports: [MuiContextMenuComponent, MuiIconComponent],
  templateUrl: './folder-selection-bar.component.html',
  styleUrl: './folder-selection-bar.component.scss',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class FolderSelectionBarComponent {
  readonly exportPhotos = output<void>();

  private readonly state = inject(LibraryStateService);
  protected readonly photos = inject(SelectedPhotos);

  readonly shown = computed(() => showsBatchBar(this.photos.count(), this.state.isSelecting()));
  readonly ratingOpen = signal(false);
  readonly ratings = computed((): MuiContextMenuEntry[] =>
    RATINGS.map((label, rating) => ({
      id: String(rating),
      label,
      ...(this.photos.commonRating() === rating ? { icon: 'check' as const } : {}),
    })),
  );
  readonly picked = computed(() => this.photos.commonFlag() === 'pick');

  rate(id: string): void {
    this.ratingOpen.set(false);
    this.photos.setRating(Number(id));
  }

  togglePick(): void {
    this.photos.setFlag(this.picked() ? 'unflagged' : 'pick');
  }
}
