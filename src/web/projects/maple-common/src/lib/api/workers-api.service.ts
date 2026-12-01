// WorkersApiService — typed HttpClient wrapper for /api/workers/*.
//
// All methods return Observable<T> per project convention.
// Consumed by WorkersComponent for both polling (getStatus) and per-stage
// runtime edits (patchConfig).

import { Injectable, inject } from '@angular/core';
import { HttpClient } from '@angular/common/http';
import { Observable } from 'rxjs';
import { API_BASE_URL } from '../workspace/api-base-url.token';

export interface WorkerConfig {
  concurrency: number;
  maxAttempts: number;
  paused: boolean;
  last_seen_target_version: number;
  /** Why the stage paused ITSELF. Absent/null for an operator pause; the
   * server clears it on every resume. Read-only from the UI. */
  pause_reason?: string | null;
  /** Operator-assigned semver version string, e.g. "v0.2.1". */
  version?: string | null;
  /** Operator custom prompt instructions (text only, schema is excluded). */
  prompt_text?: string | null;
  /** Assigned AI provider, e.g. "ollama", "openai", "anthropic", "gemini". */
  ai_provider?: string | null;
  /** Assigned AI model, e.g. "gemma4:12b", "gpt-4o-mini". */
  ai_model?: string | null;
  /** Minutes without progress before the stage shows as Stalled; unset = 60. */
  stallAfterMinutes?: number;
}

/** API status payload — one entry per stage from GET /api/workers/status. */
export interface StageStatus {
  name: string;
  status:
    | 'running'
    | 'idle'
    | 'paused'
    | 'error'
    | 'starting'
    | 'restarting'
    | 'stopped'
    | 'stalled';
  /** Dispatched but not yet completed docs. */
  inFlight: number;
  /** Configured concurrency (= config.concurrency). */
  configured: number;
  /** Total docs this stage still owes work on (version < target, not dead). */
  pending: number;
  /** Subset of `pending` whose upstream deps are met — claimable right now. */
  ready: number;
  /** Subset of `pending` waiting on an upstream stage (= pending − ready). */
  blocked: number;
  /** Dead-lettered doc count. */
  dead: number;
  /** Docs completed per minute, rolling window. */
  throughput: number;
  lastError: string | null;
  /** Persisted operator config for this stage. Null when not yet seeded. */
  config: WorkerConfig | null;
  /** Claim batch limit, derived server-side as 5×concurrency (#674). */
  batchSize: number;
}

/** One long-lived server process's latest memory sample (#4445): the API
 * process sampled on the request, then the worker and its native children as
 * the worker last persisted them. Byte counts from `process.memoryUsage()`. */
export interface ProcessMemoryRow {
  /** `api`, `worker`, `ffi-decode`, `face` or `search`. */
  process: string;
  pid: number;
  /** Which tier spawned it — both the API and the worker run `ffi-decode`
   * children. Absent on frames from a server older than #4445's follow-up. */
  owner?: 'api' | 'worker';
  rss: number;
  heapUsed: number;
  heapTotal: number;
  external: number;
  arrayBuffers: number;
  /** Epoch ms the sample was taken. */
  at: number;
}

export interface WorkersStatusResponse {
  stages: StageStatus[];
  /** Collection-level count of assets tagged `damaged` (unreadable bytes,
   * parked out of every stage). Optional so a stale frame without it reads as
   * 0 rather than NaN. */
  damaged?: number;
  newlyHiddenTotal?: number;
  /** Epoch ms when the pending / ready / dead / damaged counts were computed
   * by the worker, or null while it has never counted (every count reads 0).
   * The counts are computed in the worker process on its own cadence and
   * persisted — never on the request path (#3491). */
  countsAt?: number | null;
  /** Per-process memory, API first. Optional so a frame from an older server
   * reads as "no samples" rather than failing to render. */
  memory?: ProcessMemoryRow[];
}

/** One row in the dead-letter list — returned by GET /api/workers/:name/dead. */
export interface DeadDoc {
  id: string;
  abs_path: string | null;
  last_error: string | null;
  attempts: number;
  /** ISO 8601 string, or null if the doc never reached a terminal state. */
  processed_at: string | null;
}

export interface DeadListResponse {
  items: DeadDoc[];
}

/** One row in the damaged-files list — returned by GET /api/workers/damaged. */
export interface DamagedDoc {
  /** Asset `_id` (hex) — the queryable handle into the assets collection. */
  id: string;
  /** Content hash; the stable id an operator greps for. Null on rows that
   * never reached the exif stage that upgrades the id. */
  maple_id: string | null;
  abs_path: string | null;
  /** Stage that exhausted retries and tagged the file. */
  stage: string | null;
  /** Last error message that made the file unreadable. */
  reason: string | null;
  /** ISO 8601 timestamp the file was first tagged damaged. */
  since: string | null;
}

export interface DamagedListResponse {
  items: DamagedDoc[];
}

/** Live FFI decode-pool snapshot (GET /api/workers/performance). Top-level
 * fields describe the RAW lane (so `target` matches the `ffi_workers` knob);
 * `bitmap` breaks out the pinned single-child bitmap lane (#3527). */
export interface FfiPoolStats {
  /** Configured target pool size. */
  target: number;
  /** Workers actually spawned (lazy — ≤ target). */
  spawned: number;
  /** Workers with an in-flight decode. */
  busy: number;
  /** Requests waiting for a free worker. */
  queued: number;
  /** Bitmap-lane snapshot (same four fields). Optional so fixtures that
   * predate the lane still satisfy the type. */
  bitmap?: {
    target: number;
    spawned: number;
    busy: number;
    queued: number;
  };
}

/** Operator knobs for the daily generated-search run
 * (GET/PATCH /api/workers/generated-search/config). Mirrors
 * `GeneratedSearchConfig` in src/api/src/workers/generated-search/config.repo.ts.
 *
 * The worker ships PAUSED — it needs Ollama configured, and a paused start
 * keeps a fresh install from publishing LLM-invented collections to a widget
 * before an operator has looked at them. Clearing `paused` is what turns the
 * feature on. */
export interface GeneratedSearchConfig {
  collections_per_day: number;
  min_results: number;
  max_rounds: number;
  retention_days: number;
  /** Empty string means "inherit the describe stage's model". */
  model: string;
  paused: boolean;
  /** Run the whole loop and log what it WOULD save, writing nothing. */
  dry_run: boolean;
}

/** The most recent generated-search attempt across libraries
 * (GET /api/workers/generated-search/last-run). Mirrors `LibraryRunRecord` in
 * src/api/src/workers/generated-search/run-state.repo.ts. */
export interface GeneratedSearchLastRun {
  library_id: string;
  claim_id: string;
  day: string;
  attempts: number;
  started_at: string;
  finished_at: string | null;
  outcome: 'running' | 'saved' | 'empty' | 'failed' | 'dry-run';
  saved: number;
  error: string | null;
  trigger: 'schedule' | 'run-now';
}

/** One collection card from GET /api/generated-searches. `query` rides along
 * so the settings page can deep-link into /search with the same filters. */
export interface GeneratedSearchCard {
  id: string;
  theme: string;
  title: string;
  subtitle: string | null;
  query: Record<string, string>;
  result_count: number;
  cover_asset_id: string | null;
  generated_for: string;
}

/** The decode memory budget (#5467): the saved share of the container
 * memory limit, what that comes to, and the worker's live reservation as of
 * its last per-minute sample (null until the worker has sampled). */
export interface DecodeMemoryBudgetStatus {
  /** 0 = no cap. */
  percent: number;
  source: 'db' | 'default';
  min: number;
  max: number;
  /** Null when the cap is off. */
  budget_bytes: number | null;
  container_limit_bytes: number;
  container_current_bytes: number | null;
  container_source: 'cgroup-v2' | 'cgroup-v1' | 'host';
  live: {
    limit_bytes: number | null;
    reserved_bytes: number;
    running: number;
    waiting: number;
    at: number | null;
  } | null;
}

/** Effective performance config + clamp bounds + live pool state. */
export interface PerformanceConfig {
  /** Effective RAW decode-worker count, clamped to [min, max]. */
  ffi_workers: number;
  /** Where the effective value came from. */
  source: 'db' | 'env' | 'default';
  /** Hard clamp lower bound (1). */
  min: number;
  /** Hard clamp upper bound (16). */
  max: number;
  pool: FfiPoolStats;
  /** Absent from servers that predate #5467. */
  decode_memory_budget?: DecodeMemoryBudgetStatus;
}

/** Body of PATCH /api/workers/performance: send either field or both. */
export interface PerformancePatch {
  ffi_workers?: number;
  decode_memory_budget_percent?: number;
}

/** Response to PATCH /api/workers/performance. */
export interface PatchPerformanceResponse {
  ok: boolean;
  ffi_workers: number;
  source: 'db' | 'env' | 'default';
  pool: FfiPoolStats;
  decode_memory_budget?: DecodeMemoryBudgetStatus;
}

/** One registered migration (GET /api/workers/migration/migrations). */
export interface MigrationInfo {
  id: string;
  title: string;
  description: string;
  /** Operator toggle — a migration only runs while enabled. */
  enabled: boolean;
  status: 'idle' | 'running' | 'done' | 'error';
  /** Items moved/deduped since last enabled. */
  processed: number;
  errors: number;
  /** Items still needing transformation, as last counted by the worker —
   * null until it has counted this migration for the first time (#3491). */
  remaining: number | null;
  /** ISO timestamp of that count, null until counted. */
  remaining_at: string | null;
  last_error: string | null;
  started_at: string | null;
  finished_at: string | null;
}

export interface MigrationsResponse {
  migrations: MigrationInfo[];
}

/** Persisted per-migration state echoed back by PATCH. */
export interface MigrationState {
  enabled: boolean;
  status: 'idle' | 'running' | 'done' | 'error';
  processed: number;
  errors: number;
  last_error: string | null;
  started_at: string | null;
  finished_at: string | null;
}

export type TemporalConnectionState = 'connected' | 'unreachable' | 'unknown';

/** GET/PUT /api/workers/temporal. `unknown` = the worker has not reported on
 * the saved address yet; `checkedAt` is the epoch ms of its last report. */
export interface TemporalSettings {
  address: string;
  namespace: string;
  connection: {
    state: TemporalConnectionState;
    error: string | null;
    checkedAt: number | null;
  };
}

export type TemporalSettingsUpdate = Pick<TemporalSettings, 'address' | 'namespace'>;

@Injectable({ providedIn: 'root' })
export class WorkersApiService {
  private readonly http = inject(HttpClient);
  private readonly base = inject(API_BASE_URL);

  getStatus(): Observable<WorkersStatusResponse> {
    return this.http.get<WorkersStatusResponse>(`${this.base}/workers/status`);
  }

  listDead(name: string, limit = 50): Observable<DeadListResponse> {
    return this.http.get<DeadListResponse>(
      `${this.base}/workers/${encodeURIComponent(name)}/dead?limit=${limit}`,
    );
  }

  /** List assets tagged `damaged` (unreadable bytes, parked out of every
   * stage). Collection-level — not per-stage. */
  listDamaged(limit = 200): Observable<DamagedListResponse> {
    return this.http.get<DamagedListResponse>(`${this.base}/workers/damaged?limit=${limit}`);
  }

  /** Clear the `damaged` tag and re-queue. Pass an asset id to clear one;
   * omit it to clear every damaged asset. */
  clearDamaged(id?: string): Observable<{ ok: boolean; cleared: number }> {
    return this.http.post<{ ok: boolean; cleared: number }>(
      `${this.base}/workers/damaged/clear`,
      id ? { id } : {},
    );
  }

  pause(name: string): Observable<void> {
    return this.http.post<void>(`${this.base}/workers/${encodeURIComponent(name)}/pause`, null);
  }

  resume(name: string): Observable<void> {
    return this.http.post<void>(`${this.base}/workers/${encodeURIComponent(name)}/resume`, null);
  }

  retryDead(name: string): Observable<{ ok: boolean; reset: number }> {
    return this.http.post<{ ok: boolean; reset: number }>(
      `${this.base}/workers/${encodeURIComponent(name)}/retry-dead`,
      null,
    );
  }

  patchConfig(
    name: string,
    patch: Partial<WorkerConfig>,
  ): Observable<{ ok: boolean; config: WorkerConfig | null }> {
    return this.http.patch<{ ok: boolean; config: WorkerConfig | null }>(
      `${this.base}/workers/${encodeURIComponent(name)}/config`,
      patch,
    );
  }

  /** Read the missing-reaper prune window (hours an original must be missing
   * before its row is hard-deleted). */
  getReaperPruneWindow(): Observable<{ hours: number }> {
    return this.http.get<{ hours: number }>(`${this.base}/workers/missing-reaper/prune-window`);
  }

  /** Update the missing-reaper prune window. Takes effect on the reaper's next
   * tick (no restart). */
  setReaperPruneWindow(hours: number): Observable<{ ok: boolean; hours: number }> {
    return this.http.patch<{ ok: boolean; hours: number }>(
      `${this.base}/workers/missing-reaper/prune-window`,
      { hours },
    );
  }

  /** Read the effective FFI decode-pool size + live pool stats. */
  getPerformanceConfig(): Observable<PerformanceConfig> {
    return this.http.get<PerformanceConfig>(`${this.base}/workers/performance`);
  }

  /** Set the RAW decode-worker count and/or the decode memory budget. The
   * server clamps and persists both; the worker applies them within seconds. */
  patchPerformanceConfig(patch: PerformancePatch): Observable<PatchPerformanceResponse> {
    return this.http.patch<PatchPerformanceResponse>(`${this.base}/workers/performance`, patch);
  }

  /** List the registered one-shot migrations with their state + remaining work. */
  listMigrations(): Observable<MigrationsResponse> {
    return this.http.get<MigrationsResponse>(`${this.base}/workers/migration/migrations`);
  }

  /** Toggle a migration on/off. Enabling arms a fresh run; the worker picks it
   * up on its next tick (no restart). */
  setMigrationEnabled(
    id: string,
    enabled: boolean,
  ): Observable<{ ok: boolean; state: MigrationState }> {
    return this.http.patch<{ ok: boolean; state: MigrationState }>(
      `${this.base}/workers/migration/migrations/${encodeURIComponent(id)}`,
      { enabled },
    );
  }

  /** Reset a migration's progress back to idle/disabled. */
  resetMigration(id: string): Observable<{ ok: boolean; state: MigrationState }> {
    return this.http.patch<{ ok: boolean; state: MigrationState }>(
      `${this.base}/workers/migration/migrations/${encodeURIComponent(id)}`,
      { reset: true },
    );
  }

  /** Current generated-search knobs. */
  getGeneratedSearchConfig(): Observable<GeneratedSearchConfig> {
    return this.http.get<GeneratedSearchConfig>(`${this.base}/workers/generated-search/config`);
  }

  /** Partial edit; the server clamps out-of-range values rather than
   * rejecting them, and answers with the stored result. */
  patchGeneratedSearchConfig(
    patch: Partial<GeneratedSearchConfig>,
  ): Observable<{ ok: boolean; config: GeneratedSearchConfig }> {
    return this.http.patch<{ ok: boolean; config: GeneratedSearchConfig }>(
      `${this.base}/workers/generated-search/config`,
      patch,
    );
  }

  /** The latest attempt, or null when the job has never run. */
  getGeneratedSearchLastRun(): Observable<{ last_run: GeneratedSearchLastRun | null }> {
    return this.http.get<{ last_run: GeneratedSearchLastRun | null }>(
      `${this.base}/workers/generated-search/last-run`,
    );
  }

  /** Kick one generated-search pass now. Returns immediately; refuses with
   * `started: false` while a pass is already in flight. */
  runGeneratedSearchNow(): Observable<{ started: boolean; reason?: string }> {
    return this.http.post<{ started: boolean; reason?: string }>(
      `${this.base}/workers/generated-search/run`,
      null,
    );
  }

  /** The most recent day's collections for a library. Omitting `date` asks
   * for the latest day that produced anything, so a late or empty run shows
   * yesterday's set rather than an empty panel. */
  getGeneratedSearches(libraryId: string): Observable<{ results: GeneratedSearchCard[] }> {
    return this.http.get<{ results: GeneratedSearchCard[] }>(
      `${this.base}/generated-searches?libraryId=${encodeURIComponent(libraryId)}`,
    );
  }

  getTemporalSettings(): Observable<TemporalSettings> {
    return this.http.get<TemporalSettings>(`${this.base}/workers/temporal`);
  }

  saveTemporalSettings(update: TemporalSettingsUpdate): Observable<TemporalSettings> {
    return this.http.put<TemporalSettings>(`${this.base}/workers/temporal`, update);
  }
}
