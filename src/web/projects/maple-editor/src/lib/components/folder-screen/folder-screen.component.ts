import {
  ChangeDetectionStrategy,
  Component,
  computed,
  effect,
  inject,
  input,
  output,
  untracked,
  viewChild,
} from '@angular/core';
import { CdkDropListGroup } from '@angular/cdk/drag-drop';
import { ScrollingModule } from '@angular/cdk/scrolling';
import { LayoutService } from '@maple-ui';
import { LibraryStateService } from '../../state/library-state.service';
import { AssetGridComponent } from '../asset-grid/asset-grid.component';
import { DropZoneComponent } from '../drop-zone/drop-zone.component';
import { FolderTreeComponent } from '../folder-tree/folder-tree.component';
import { FolderHeadComponent } from './folder-head.component';
import type { FolderAction, MoreState } from './folder-more-menu';
import { FolderPathLineComponent, pathTo } from './folder-path-line.component';
import { FolderSelectionBarComponent } from './folder-selection-bar.component';

/** The Transit 5.4 folder screen: the folder tree, the open folder with its
 * name in large type and its photos by day, and the path line under both. */
@Component({
  selector: 'app-folder-screen',
  standalone: true,
  imports: [
    CdkDropListGroup,
    ScrollingModule,
    AssetGridComponent,
    DropZoneComponent,
    FolderTreeComponent,
    FolderHeadComponent,
    FolderPathLineComponent,
    FolderSelectionBarComponent,
  ],
  templateUrl: './folder-screen.component.html',
  styleUrl: './folder-screen.component.scss',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class FolderScreenComponent {
  readonly settings = input.required<MoreState['settings']>();
  readonly action = output<FolderAction>();
  readonly openSources = output<void>();

  protected readonly state = inject(LibraryStateService);
  private readonly layout = inject(LayoutService).layout;
  private readonly dropZone = viewChild.required(DropZoneComponent);

  protected readonly treeShown = computed(
    () => this.layout() !== 'phone' && this.state.sidebarVisible(),
  );
  protected readonly query = computed(() => this.state.searchQuery().trim());

  /** What to say in place of photos: the filter matched nothing, or the folder
   * has no photos of its own. The view filter's own message is in the grid. */
  protected readonly message = computed((): 'no-match' | 'empty' | null => {
    const id = this.state.selectedSourceId();
    const folders = this.state.foldersInSelectedFolder().length;
    const nothing = this.state.assetsInSelectedFolder().length + folders === 0;
    if (this.query()) return nothing ? 'no-match' : null;
    const own = this.state.searchMatchedAssetsInSelectedFolder().length > 0;
    const settled = !this.state.backendLoading() && !this.state.backendError();
    const topOfTree = pathTo(this.state.sidebarTree(), id).length === 1;
    return own || !settled || !id || (topOfTree && folders > 0) ? null : 'empty';
  });

  constructor() {
    effect(() => {
      const id = this.state.selectedSourceId();
      untracked(() => {
        this.state.searchQuery.set('');
        for (const { id: folder } of pathTo(this.state.sidebarTree(), id)) {
          this.state.setFolderOpen(folder, true);
        }
      });
    });
  }

  onAction(action: FolderAction): void {
    if (action === 'open-folder') return this.dropZone().pickFolder();
    if (action === 'import-files') return this.dropZone().pickFiles();
    this.action.emit(action);
  }
}
