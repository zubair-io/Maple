// BatchRenameService — HTTP orchestration for the Batch Rename dialog
// (#2640). Talks to `POST /api/assets/batch-rename/preview` (dry-run) and
// `POST /api/assets/batch-rename` (apply, sequential — see
// `src/api/src/library/batch-rename.ts`'s module doc for why sequential
// application matters for self-colliding templates).
//
// The endpoints want server asset ids; the grid only carries `slug:relPath`
// addresses (see `AssetRenameService`'s doc on the same gap for single
// rename). `resolveIds` bridges that the same way `renameAsset` does for
// one asset at a time — `BunApiBackendService.getAssetDetailsByAddress` per
// address, run in parallel via `forkJoin` since there's no bulk
// address-resolution endpoint. An address that fails to resolve (network
// blip, or the asset was deleted between selection and dialog-open) is kept
// in the result set with `id: null` rather than silently dropped — preview
// and apply both turn that into a per-row error so the dialog's "every
// selected file gets a result" guarantee holds even for that edge case.
//
// Not injected directly by shared components — like `AssetRenameService`,
// this is wired up only from Self Hosted's composition root, behind the
// `BATCH_RENAME_ENABLED` token (`batch-rename-capability.ts`).

import { Injectable, inject } from '@angular/core';
import { HttpClient } from '@angular/common/http';
import { Observable, concat, forkJoin, map, of, catchError, switchMap, toArray } from 'rxjs';
import { API_BASE_URL } from '../workspace/api-base-url.token';
import { BunApiBackendService } from '../api/bun-api-backend.service';
import { renameCompanions, withCompanionPreview } from './batch-rename-companions';
import { FolderOccupancyService } from '../stack/folder-occupancy.service';
import { StackPairOpsService } from '../stack/stack-pair-ops.service';
import { errorMessage } from '@maple-ui/util';
import type {
  BatchRenameApplyResult,
  BatchRenameCollisionPolicy,
  BatchRenameItemResult,
  BatchRenamePreviewItem,
  BatchRenameSelection,
  BatchRenameSummary,
  BatchRenameTemplateOptions,
  ResolvedBatchRenameId,
} from './batch-rename.types';

interface RawPreviewItem {
  id: string;
  old_filename: string | null;
  new_filename: string | null;
  error: string | null;
  duplicate: boolean;
}

interface RawPreviewResponse {
  items: RawPreviewItem[];
}

interface RawApplyResult {
  id: string;
  kind: 'relocated' | 'skipped' | 'not-found' | 'invalid' | 'error';
  old_filename?: string;
  new_filename?: string;
  companion_new_filename?: string;
  collision_filename?: string;
  renamed_on_collision?: boolean;
  extension_changed?: boolean;
  reason?: string;
  error?: string;
}

interface RawApplyResponse {
  summary: BatchRenameSummary;
  results: RawApplyResult[];
}

function unresolvedPreviewItem(row: ResolvedBatchRenameId): BatchRenamePreviewItem {
  return {
    address: row.address,
    oldFilename: row.filename,
    newFilename: null,
    error: 'Could not resolve this asset',
    duplicate: false,
  };
}

function unresolvedApplyResult(row: ResolvedBatchRenameId): BatchRenameItemResult {
  return { address: row.address, kind: 'error', error: 'Could not resolve this asset' };
}

// One small mapper per `RawApplyResult.kind`, dispatched through a lookup
// table rather than a single branching `switch` — keeps each function's own
// complexity trivial (fallow flagged the switch-form as CRITICAL: 13
// cyclomatic / 8 cognitive) while staying exhaustive over the union, since
// `APPLY_RESULT_MAPPERS`'s key type is `RawApplyResult['kind']` itself.

function mapRelocated(address: string, raw: RawApplyResult): BatchRenameItemResult {
  return {
    address,
    kind: 'relocated',
    oldFilename: raw.old_filename ?? '',
    newFilename: raw.new_filename ?? '',
    renamedOnCollision: raw.renamed_on_collision ?? false,
    extensionChanged: raw.extension_changed ?? false,
  };
}

function mapSkipped(address: string, raw: RawApplyResult): BatchRenameItemResult {
  return { address, kind: 'skipped', reason: raw.reason ?? 'skipped' };
}

function mapNotFound(address: string): BatchRenameItemResult {
  return { address, kind: 'not-found' };
}

function mapInvalid(address: string, raw: RawApplyResult): BatchRenameItemResult {
  return { address, kind: 'invalid', error: raw.error ?? 'invalid template result' };
}

function mapErrorResult(address: string, raw: RawApplyResult): BatchRenameItemResult {
  return { address, kind: 'error', error: raw.error ?? 'unknown error' };
}

const APPLY_RESULT_MAPPERS: Record<
  RawApplyResult['kind'],
  (address: string, raw: RawApplyResult) => BatchRenameItemResult
> = {
  relocated: mapRelocated,
  skipped: mapSkipped,
  'not-found': mapNotFound,
  invalid: mapInvalid,
  error: mapErrorResult,
};

function mapApplyResult(address: string, raw: RawApplyResult): BatchRenameItemResult {
  return APPLY_RESULT_MAPPERS[raw.kind](address, raw);
}

@Injectable({ providedIn: 'root' })
export class BatchRenameService {
  private readonly http = inject(HttpClient);
  private readonly base = inject(API_BASE_URL);
  private readonly api = inject(BunApiBackendService);
  private readonly occupancy = inject(FolderOccupancyService);
  private readonly pairOps = inject(StackPairOpsService);

  /** Resolve every `address` to its server asset id, in the caller's order. Never
   * errors as a whole — a single address's resolution failure becomes
   * `id: null` on its row instead of failing the other rows. */
  resolveIds(selections: BatchRenameSelection[]): Observable<ResolvedBatchRenameId[]> {
    if (selections.length === 0) return of([]);
    if (!selections.some((selection) => selection.companion)) {
      return this.resolveRows(selections, false);
    }
    return this.pairOps
      .supported()
      .pipe(switchMap((supported) => this.resolveRows(selections, supported)));
  }

  private resolveRows(
    selections: BatchRenameSelection[],
    resolveCompanion: boolean,
  ): Observable<ResolvedBatchRenameId[]> {
    return forkJoin(
      selections.map((selection) =>
        forkJoin({
          id: this.api.getAssetDetailsByAddress(selection.address).pipe(
            map((detail) => detail.id),
            catchError(() => of<string | null>(null)),
          ),
          companionId:
            resolveCompanion && selection.companion
              ? this.api.getAssetDetailsByAddress(selection.companion.address).pipe(
                  map((detail) => detail.id),
                  catchError(() => of<string | null>(null)),
                )
              : of<string | null | undefined>(undefined),
        }).pipe(
          map(({ id, companionId }) => ({
            address: selection.address,
            filename: selection.filename,
            id,
            ...(selection.companion
              ? {
                  companion: {
                    ...selection.companion,
                    ...(companionId !== undefined ? { id: companionId } : {}),
                  },
                }
              : {}),
          })),
        ),
      ),
    );
  }

  /** Dry-run: render every resolved id's new filename without writing
   * anything. Order-preserving against `resolved` (unresolved rows are
   * synthesized locally, no network round-trip for them). */
  preview(
    resolved: ResolvedBatchRenameId[],
    options: BatchRenameTemplateOptions,
  ): Observable<BatchRenamePreviewItem[]> {
    const withIds = resolved.filter(
      (row): row is ResolvedBatchRenameId & { id: string } => row.id !== null,
    );
    if (withIds.length === 0) {
      return of(resolved.map(unresolvedPreviewItem));
    }
    return this.http
      .post<RawPreviewResponse>(`${this.base}/assets/batch-rename/preview`, {
        ids: withIds.map((row) => row.id),
        source_addresses: withIds.map((row) => row.address),
        template: options.template,
        sequence_start: options.sequenceStart,
        sequence_pad_width: options.sequencePadWidth,
      })
      .pipe(
        map((res) => {
          const byAddress = new Map(withIds.map((row, i) => [row.address, res.items[i]!]));
          const items = resolved.map((row) => {
            if (row.id === null) return unresolvedPreviewItem(row);
            const item = byAddress.get(row.address)!;
            return {
              address: row.address,
              oldFilename: item.old_filename,
              newFilename: item.new_filename,
              error: item.error,
              duplicate: item.duplicate,
            };
          });
          return withCompanionPreview(items, resolved);
        }),
      );
  }

  /** Apply the template, sequentially, via the server's batch-rename route.
   * Unresolved rows never reach the server — they're folded into the
   * summary/result list as `kind: 'error'` so "every selected file gets a
   * result" holds even when resolution failed for some of them. */
  apply(
    resolved: ResolvedBatchRenameId[],
    options: BatchRenameTemplateOptions,
    collision: BatchRenameCollisionPolicy,
  ): Observable<BatchRenameApplyResult> {
    const withIds = resolved.filter(
      (row): row is ResolvedBatchRenameId & { id: string } => row.id !== null,
    );
    const unresolvedResults = resolved.filter((row) => row.id === null).map(unresolvedApplyResult);
    const supported$ = withIds.some((row) => row.companion) ? this.pairOps.supported() : of(false);
    return supported$.pipe(
      switchMap((pairSupported) => {
        const refused = pairSupported
          ? withIds.filter((row) => row.companion && !row.companion.id)
          : [];
        const sent = withIds.filter((row) => !refused.includes(row));
        const refusedResults: BatchRenameItemResult[] = refused.map((row) => ({
          address: row.address,
          kind: 'skipped',
          reason: `Could not resolve its JPEG ${row.companion!.filename}, so both files kept their names`,
        }));
        if (sent.length === 0) {
          return of({
            summary: {
              total: unresolvedResults.length + refusedResults.length,
              relocated: 0,
              skipped: refusedResults.length,
              failed: unresolvedResults.length,
            },
            results: [...refusedResults, ...unresolvedResults],
          });
        }
        const runs: { start: number; rows: typeof sent }[] = [];
        sent.forEach((row) => {
          const index = withIds.indexOf(row);
          const last = runs.at(-1);
          if (last && last.start + last.rows.length === index) last.rows.push(row);
          else runs.push({ start: index, rows: [row] });
        });
        const requests = runs.map((run) =>
          this.http
            .post<RawApplyResponse>(`${this.base}/assets/batch-rename`, {
              ids: run.rows.map((row) => row.id),
              source_addresses: run.rows.map((row) => row.address),
              template: options.template,
              sequence_start: options.sequenceStart + run.start,
              sequence_pad_width: options.sequencePadWidth,
              collision,
              ...(pairSupported
                ? { companion_ids: run.rows.map((row) => row.companion?.id ?? null) }
                : {}),
            })
            .pipe(
              map((res) => ({ run, res, error: null as string | null })),
              catchError((err: unknown) =>
                of({ run, res: null as RawApplyResponse | null, error: errorMessage(err) }),
              ),
            ),
        );
        return concat(...requests).pipe(
          toArray(),
          map((parts) => {
            const resolvedResults = parts.flatMap(({ run, res, error }) =>
              !res
                ? run.rows.map(
                    (row): BatchRenameItemResult => ({
                      address: row.address,
                      kind: 'error',
                      error: error ?? 'unknown error',
                    }),
                  )
                : run.rows.flatMap((row, i) => {
                    const raw = res.results[i]!;
                    const mapped = mapApplyResult(row.address, raw);
                    if (!pairSupported || !row.companion) return [mapped];
                    if (mapped.kind === 'relocated' && raw.companion_new_filename) {
                      return [
                        mapped,
                        {
                          address: row.companion.address,
                          kind: 'relocated',
                          oldFilename: row.companion.filename,
                          newFilename: raw.companion_new_filename,
                          renamedOnCollision: false,
                          extensionChanged: false,
                        } as BatchRenameItemResult,
                      ];
                    }
                    if (mapped.kind === 'skipped' && raw.collision_filename) {
                      return [
                        mapped,
                        {
                          address: row.companion.address,
                          kind: 'skipped',
                          reason: `${raw.collision_filename} already exists, so ${row.companion.filename} kept its name`,
                        } as BatchRenameItemResult,
                      ];
                    }
                    return [mapped];
                  }),
            );
            const results = [...resolvedResults, ...refusedResults, ...unresolvedResults];
            const failedRuns = parts.filter((part) => !part.res);
            const summary: BatchRenameSummary = {
              total:
                parts.reduce(
                  (sum, part) => sum + (part.res?.summary.total ?? part.run.rows.length),
                  0,
                ) +
                unresolvedResults.length +
                refusedResults.length,
              relocated: parts.reduce((sum, part) => sum + (part.res?.summary.relocated ?? 0), 0),
              skipped:
                parts.reduce((sum, part) => sum + (part.res?.summary.skipped ?? 0), 0) +
                refusedResults.length,
              failed:
                parts.reduce((sum, part) => sum + (part.res?.summary.failed ?? 0), 0) +
                failedRuns.reduce((sum, part) => sum + part.run.rows.length, 0) +
                unresolvedResults.length,
            };
            return { summary, results };
          }),
          switchMap((applied) =>
            pairSupported
              ? of(applied)
              : renameCompanions(
                  { api: this.api, occupancy: this.occupancy },
                  sent,
                  applied,
                  collision,
                ),
          ),
        );
      }),
    );
  }
}
