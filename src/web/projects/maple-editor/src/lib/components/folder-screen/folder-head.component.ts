import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  HostListener,
  computed,
  inject,
  input,
  output,
  viewChild,
} from '@angular/core';
import { MuiIconComponent } from '@maple-ui';
import { LibraryStateService } from '../../state/library-state.service';
import { isApplePlatform } from '../../workspace/capabilities/drag-move-platform';
import { FolderMoreComponent } from './folder-more.component';
import type { FolderAction, MoreState } from './folder-more-menu';
import { folderSummary } from './folder-summary';

/** The folder's name in large type, with Filter, Select and More on its line
 * and what the folder holds under them. */
@Component({
  selector: 'app-folder-head',
  standalone: true,
  imports: [MuiIconComponent, FolderMoreComponent],
  templateUrl: './folder-head.component.html',
  styleUrl: './folder-head.component.scss',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class FolderHeadComponent {
  readonly settings = input.required<MoreState['settings']>();
  readonly action = output<FolderAction>();

  protected readonly state = inject(LibraryStateService);
  private readonly filterField = viewChild.required<ElementRef<HTMLInputElement>>('filterField');

  readonly title = computed(() => this.state.selectedSourceLabel() || 'Photos');
  readonly summary = computed(() =>
    folderSummary(
      this.state.assets().filter((asset) => asset.folderId === this.state.selectedSourceId()),
      this.state.assetsInSelectedFolder(),
      this.state.foldersInSelectedFolder(),
    ),
  );
  protected readonly shortcut = isApplePlatform() ? '⌘F' : 'Ctrl F';

  onFilterInput(event: Event): void {
    this.state.searchQuery.set((event.target as HTMLInputElement).value);
  }

  clearFilter(event: Event): void {
    event.stopPropagation();
    this.state.searchQuery.set('');
    this.filterField().nativeElement.blur();
  }

  @HostListener('document:keydown', ['$event'])
  onKeydown(event: KeyboardEvent): void {
    const chord = isApplePlatform() ? event.metaKey : event.ctrlKey;
    if (!chord || event.altKey || event.shiftKey || event.key.toLowerCase() !== 'f') return;
    if (document.querySelector('[aria-modal="true"]')) return;
    event.preventDefault();
    this.filterField().nativeElement.select();
  }
}
