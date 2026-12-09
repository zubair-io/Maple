import { InjectionToken, Provider, Type } from '@angular/core';

export interface FolderTreeExtensions {
  readonly header: Type<unknown>;
  /** Drawn above the folder list's label, at the top of the sidebar. */
  readonly body: Type<unknown>;
  /** The folder list's label; "Library" when absent. */
  readonly label?: string;
  /** Automatically unfold a selected library root. Defaults to true. A host
   * that shows roots under another section can retain their own fold instead. */
  readonly expandSelectedLibraryRoot?: boolean;
  /** Drawn under the selected folder's row, before its child folders. The
   * component receives `SelectedFolderAccessoryInputs` as inputs. */
  readonly selectedFolderAccessory?: Type<unknown>;
}

/** The selected row's folder address (the same value as
 * `LibraryStateService.selectedSourceId()`) and its depth in the tree, 0 for
 * a library root. A row indents 16px per depth; content that reads as the
 * folder's children sits at `depth + 1`. */
export type SelectedFolderAccessoryInputs = {
  readonly address: string;
  readonly depth: number;
};

/** Optional app-owned controls for the shared folder-tree layout slots. */
export const FOLDER_TREE_EXTENSIONS = new InjectionToken<FolderTreeExtensions | null>(
  'FOLDER_TREE_EXTENSIONS',
  { providedIn: 'root', factory: () => null },
);

export function provideFolderTreeExtensions(extensions: FolderTreeExtensions): Provider {
  return { provide: FOLDER_TREE_EXTENSIONS, useValue: extensions };
}
