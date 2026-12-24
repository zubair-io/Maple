import { ChangeDetectionStrategy, Component, computed, inject, output } from '@angular/core';
import { LayoutService, MuiIconComponent } from '@maple-ui';
import type { SidebarEntry } from '../../models/folder';
import { selectSidebarEntry } from '../../shells/browse-shell/source-selection';
import { LibraryStateService } from '../../state/library-state.service';

interface Crumb {
  id: string;
  label: string;
}

/** The entries from the top of the tree down to `id`, headings left out. */
export function pathTo(entries: readonly SidebarEntry[], id: string): Crumb[] {
  for (const entry of entries) {
    const below = entry.id === id ? [] : pathTo(entry.children ?? [], id);
    if (entry.id !== id && below.length === 0) continue;
    const named = entry.kind === 'section' ? [] : [{ id: entry.id, label: entry.label }];
    return [...named, ...below];
  }
  return [];
}

/** Where you are, along the foot of the window. The camera shows or hides the
 * folder tree; on a phone it opens the list of sources. */
@Component({
  selector: 'app-folder-path-line',
  standalone: true,
  imports: [MuiIconComponent],
  templateUrl: './folder-path-line.component.html',
  styleUrl: './folder-path-line.component.scss',
  host: { role: 'navigation', 'aria-label': 'Folder path' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class FolderPathLineComponent {
  readonly openSources = output<void>();

  protected readonly state = inject(LibraryStateService);
  private readonly layout = inject(LayoutService).layout;
  protected readonly phone = computed(() => this.layout() === 'phone');
  readonly crumbs = computed(() => pathTo(this.state.sidebarTree(), this.state.selectedSourceId()));
  readonly treeLabel = computed(() => (this.state.sidebarVisible() ? 'Hide' : 'Show') + ' folders');

  go(id: string): void {
    selectSidebarEntry(this.state, id);
  }
}
