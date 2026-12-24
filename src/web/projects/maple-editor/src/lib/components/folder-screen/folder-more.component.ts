import {
  ChangeDetectionStrategy,
  Component,
  computed,
  inject,
  input,
  output,
  signal,
} from '@angular/core';
import { MuiContextMenuComponent, MuiIconComponent } from '@maple-ui';
import { STORAGE_KEYS, TypedStorage } from '@maple-ui/util';
import { FolderAccessService } from '../../folder-access/folder-access.service';
import { LibraryStateService } from '../../state/library-state.service';
import { SelectedPhotos } from '../batch-bar/selected-photos.service';
import {
  choiceOf,
  moreEntries,
  type FolderAction,
  type MoreChoice,
  type MoreState,
} from './folder-more-menu';

/** More, at the end of the folder's title line: everything the screen can do
 * that has no control of its own. */
@Component({
  selector: 'app-folder-more',
  standalone: true,
  imports: [MuiContextMenuComponent, MuiIconComponent],
  templateUrl: './folder-more.component.html',
  styleUrl: './folder-more.component.scss',
  host: { class: 'relative inline-flex' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class FolderMoreComponent {
  readonly settings = input.required<MoreState['settings']>();
  readonly action = output<FolderAction>();

  private readonly state = inject(LibraryStateService);
  private readonly photos = inject(SelectedPhotos);
  private readonly folderAccess = inject(FolderAccessService);

  readonly open = signal(false);
  readonly entries = computed(() => {
    const shown = this.state.assetsInSelectedFolder();
    const selected = this.state.selectedAssetIds();
    return moreEntries({
      hasFsAccess: this.folderAccess.hasFsAccess,
      selecting: this.state.isSelecting(),
      selectedCount: selected.size,
      allSelected: shown.length > 0 && shown.every((asset) => selected.has(asset.id)),
      settings: this.settings(),
      filter: this.state.filter(),
      sort: this.state.sort(),
      thumbSize: this.state.thumbSize(),
    });
  });

  choose(id: string): void {
    this.open.set(false);
    this.run(choiceOf(id));
  }

  private run(choice: MoreChoice): void {
    switch (choice.kind) {
      case 'action':
        return this.action.emit(choice.action);
      case 'select-all':
        return this.state.selectMany(this.state.assetsInSelectedFolder().map((a) => a.id));
      case 'select-none':
        return this.state.clearSelection();
      case 'flag':
        return this.photos.setFlag(choice.flag);
      case 'filter':
        this.state.filter.set(choice.filter);
        return TypedStorage.set(STORAGE_KEYS.FILTER, choice.filter);
      case 'sort':
        this.state.sort.set(choice.sort);
        return TypedStorage.set(STORAGE_KEYS.SORT, choice.sort);
      case 'size':
        this.state.thumbSize.set(choice.size);
        return TypedStorage.setRaw(STORAGE_KEYS.THUMB_SIZE, String(choice.size));
    }
  }
}
