import { describe, it, expect, beforeEach, afterEach } from 'vitest';
import { TestBed } from '@angular/core/testing';
import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import {
  WorkersApiService,
  type WorkersStatusResponse,
  type WorkerConfig,
  type DeadListResponse,
  type PerformanceConfig,
  type PatchPerformanceResponse,
  type TemporalSettings,
} from './workers-api.service';
import { API_BASE_URL } from '../workspace/api-base-url.token';

const MOCK_STATUS: WorkersStatusResponse = {
  stages: [
    {
      name: 'hash',
      status: 'running',
      inFlight: 3,
      configured: 4,
      pending: 1247,
      ready: 1200,
      blocked: 47,
      dead: 0,
      throughput: 18,
      lastError: null,
      config: {
        concurrency: 4,
        maxAttempts: 5,
        paused: false,
        last_seen_target_version: 0,
      },
      batchSize: 20,
    },
  ],
};

describe('WorkersApiService', () => {
  let svc: WorkersApiService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [
        provideHttpClient(),
        provideHttpClientTesting(),
        WorkersApiService,
        { provide: API_BASE_URL, useValue: '/api' },
      ],
    });
    svc = TestBed.inject(WorkersApiService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('getStatus() GET /api/workers/status', () => {
    let result: WorkersStatusResponse | undefined;
    svc.getStatus().subscribe((r) => (result = r));
    http.expectOne('/api/workers/status').flush(MOCK_STATUS);
    expect(result).toEqual(MOCK_STATUS);
  });

  it('pause() POST /api/workers/hash/pause', () => {
    let called = false;
    svc.pause('hash').subscribe(() => (called = true));
    http
      .expectOne({ method: 'POST', url: '/api/workers/hash/pause' })
      .flush(null, { status: 204, statusText: 'No Content' });
    expect(called).toBe(true);
  });

  it('resume() POST /api/workers/hash/resume', () => {
    let called = false;
    svc.resume('hash').subscribe(() => (called = true));
    http
      .expectOne({ method: 'POST', url: '/api/workers/hash/resume' })
      .flush(null, { status: 204, statusText: 'No Content' });
    expect(called).toBe(true);
  });

  it('retryDead() POST /api/workers/face/retry-dead returns { ok, reset }', () => {
    let result: { ok: boolean; reset: number } | undefined;
    svc.retryDead('face').subscribe((r) => (result = r));
    http
      .expectOne({ method: 'POST', url: '/api/workers/face/retry-dead' })
      .flush({ ok: true, reset: 3 });
    expect(result?.ok).toBe(true);
    expect(result?.reset).toBe(3);
  });

  it('patchConfig() PATCH /api/workers/exif/config returns { ok, config }', () => {
    let result: { ok: boolean; config: WorkerConfig | null } | undefined;
    svc.patchConfig('exif', { concurrency: 8 }).subscribe((r) => (result = r));
    const req = http.expectOne('/api/workers/exif/config');
    expect(req.request.method).toBe('PATCH');
    expect(req.request.body).toEqual({ concurrency: 8 });
    req.flush({
      ok: true,
      config: {
        concurrency: 8,
        maxAttempts: 5,
        paused: false,
        last_seen_target_version: 0,
      },
    });
    expect(result?.ok).toBe(true);
    expect(result?.config?.concurrency).toBe(8);
  });

  it('getPerformanceConfig() GET /api/workers/performance', () => {
    let result: PerformanceConfig | undefined;
    svc.getPerformanceConfig().subscribe((r) => (result = r));
    const req = http.expectOne('/api/workers/performance');
    expect(req.request.method).toBe('GET');
    const payload: PerformanceConfig = {
      ffi_workers: 4,
      source: 'db',
      min: 1,
      max: 16,
      pool: { target: 4, spawned: 2, busy: 1, queued: 0 },
    };
    req.flush(payload);
    expect(result).toEqual(payload);
  });

  it('patchPerformanceConfig() PATCH /api/workers/performance sends { ffi_workers }', () => {
    let result: PatchPerformanceResponse | undefined;
    svc.patchPerformanceConfig({ ffi_workers: 8 }).subscribe((r) => (result = r));
    const req = http.expectOne('/api/workers/performance');
    expect(req.request.method).toBe('PATCH');
    expect(req.request.body).toEqual({ ffi_workers: 8 });
    req.flush({
      ok: true,
      ffi_workers: 8,
      source: 'db',
      pool: { target: 8, spawned: 0, busy: 0, queued: 0 },
    });
    expect(result?.ok).toBe(true);
    expect(result?.ffi_workers).toBe(8);
  });

  it('listDead() GET /api/workers/face/dead?limit=N returns the items array', () => {
    let result: DeadListResponse | undefined;
    svc.listDead('face', 25).subscribe((r) => (result = r));
    const req = http.expectOne('/api/workers/face/dead?limit=25');
    expect(req.request.method).toBe('GET');
    const payload: DeadListResponse = {
      items: [
        {
          id: 'abc',
          abs_path: '/photos/a.dng',
          last_error: 'OOM',
          attempts: 5,
          processed_at: '2026-05-11T12:00:00Z',
        },
      ],
    };
    req.flush(payload);
    expect(result).toEqual(payload);
  });

  it('getTemporalSettings() GET /api/workers/temporal', () => {
    let result: TemporalSettings | undefined;
    svc.getTemporalSettings().subscribe((r) => (result = r));
    const req = http.expectOne('/api/workers/temporal');
    expect(req.request.method).toBe('GET');
    const payload: TemporalSettings = {
      address: '127.0.0.1:7233',
      namespace: 'default',
      connection: { state: 'connected', error: null, checkedAt: 1_780_000_000_000 },
    };
    req.flush(payload);
    expect(result).toEqual(payload);
  });

  it('saveTemporalSettings() PUT /api/workers/temporal sends { address, namespace }', () => {
    let result: TemporalSettings | undefined;
    svc
      .saveTemporalSettings({ address: 'temporal:7233', namespace: 'maple' })
      .subscribe((r) => (result = r));
    const req = http.expectOne('/api/workers/temporal');
    expect(req.request.method).toBe('PUT');
    expect(req.request.body).toEqual({ address: 'temporal:7233', namespace: 'maple' });
    const payload: TemporalSettings = {
      address: 'temporal:7233',
      namespace: 'maple',
      connection: { state: 'unknown', error: null, checkedAt: null },
    };
    req.flush(payload);
    expect(result).toEqual(payload);
  });
});
