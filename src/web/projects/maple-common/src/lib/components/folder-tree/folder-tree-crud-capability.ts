import { InjectionToken } from '@angular/core';
import type { Observable } from 'rxjs';

export interface FolderMoveResult {
  abs_path: string;
}

/** `move()`'s per-call outcome. A 409 means `/:id/move`'s own "refuse to
 * clobber an existing destination" check rejected the rename — the target
 * name is already taken in this folder, not a network/server failure — so
 * it resolves to `{ kind: 'collision' }` instead of throwing, the same
 * "expected outcome, not a generic HTTP failure" contract
 * `TrashApiService.deleteAsset`'s 409 handling already uses. Any other
 * error (network, 404, 500) still propagates through the observable's
 * error channel. */
export type FolderMoveOutcome = { kind: 'ok'; result: FolderMoveResult } | { kind: 'collision' };

/** One asset's outcome within a recursive folder trash batch. */
export interface FolderTrashBatchItem {
  assetId: string;
  filename: string;
  ok: boolean;
  error?: string;
}

/** Mirrors the server's `FolderBatchSummary` (`library/folder-trash.ts`,
 * PR #2695) — a partial-failure batch summary, not a single pass/fail. */
export interface FolderTrashSummary {
  total: number;
  succeeded: number;
  failed: number;
  items: FolderTrashBatchItem[];
}

/**
 * Folder CRUD on a registered filesystem library: the row context menu's New
 * Folder, Rename and Move to Trash. A server-backed host provides it; without
 * one the token is `null` and the row handlers never fire.
 *
 * The token does not itself pull in `FolderTreeCrudComponent`'s code. That
 * component is referenced from the folder tree exclusively inside an `@defer`
 * block, so it and the menu and dialog components it imports code-split into
 * their own chunk, fetched only once a user opens the menu.
 */
export interface FolderCrud {
  mkdir(folderId: string, targetRelPath: string): Observable<FolderMoveResult>;
  move(
    folderId: string,
    sourceRelPath: string,
    targetRelPath: string,
  ): Observable<FolderMoveOutcome>;
  trashFolder(folderId: string, targetRelPath: string): Observable<FolderTrashSummary>;
}

export const FOLDER_CRUD = new InjectionToken<FolderCrud | null>('FOLDER_CRUD', {
  providedIn: 'root',
  factory: () => null,
});
