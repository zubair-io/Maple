import { describe, expect, it } from 'bun:test';
import { previewProber } from './ffi-pool-probe.ts';
import type { PendingRequest } from './ffi-pool-slots.ts';
import type { FfiResponse, PreviewProbe } from './raw_ffi-protocol.ts';

const probe: PreviewProbe = { pixels: 120_000, path: 'int8' };

function harness(options: { timeoutMs?: number; maxOutstanding?: number } = {}) {
  const sent: PendingRequest[] = [];
  let ids = 0;
  const probeRaw = previewProber({
    send: (request) => sent.push(request),
    nextId: () => ++ids,
    ...options,
  });
  const answer = (index: number, response: Partial<FfiResponse>) =>
    sent[index]!.onResponse({
      type: 'previewProbe',
      id: index + 1,
      ok: true,
      ...response,
    } as FfiResponse);
  return { probeRaw, sent, answer };
}

describe('previewProber', () => {
  it('resolves with what the child reports, and null for anything it cannot report', async () => {
    const { probeRaw, sent, answer } = harness();
    const first = probeRaw('/a.dng');
    expect(answer(0, { probe })).toBe(true);
    expect(await first).toEqual(probe);

    const second = probeRaw('/b.dng');
    answer(1, {});
    expect(await second).toBeNull();

    const third = probeRaw('/c.dng');
    answer(2, { ok: false, error: 'boom' } as Partial<FfiResponse>);
    expect(await third).toBeNull();

    const fourth = probeRaw('/d.dng');
    sent[3]!.onError(new Error('child died'));
    expect(await fourth).toBeNull();
  });

  it('ignores a reply of another type', () => {
    const { probeRaw, sent } = harness();
    void probeRaw('/a.dng');
    expect(sent[0]!.onResponse({ type: 'renderThumb', id: 1, ok: true })).toBe(false);
  });

  it('gives up on a child that does not answer, without waiting for it', async () => {
    const { probeRaw } = harness({ timeoutMs: 10 });
    const started = performance.now();
    expect(await probeRaw('/stuck.dng')).toBeNull();
    expect(performance.now() - started).toBeLessThan(2_000);
  });

  it('stops sending once enough probes are waiting, and resumes when one is answered', async () => {
    const { probeRaw, sent, answer } = harness({ timeoutMs: 5, maxOutstanding: 2 });
    const stalled = [probeRaw('/1.dng'), probeRaw('/2.dng')];
    expect(await probeRaw('/3.dng')).toBeNull();
    expect(sent).toHaveLength(2);
    expect(await Promise.all(stalled)).toEqual([null, null]);
    expect(await probeRaw('/4.dng')).toBeNull();
    expect(sent).toHaveLength(2);

    answer(0, { probe });
    await Bun.sleep(0);
    const resumed = probeRaw('/5.dng');
    expect(sent).toHaveLength(3);
    answer(2, { probe });
    expect(await resumed).toEqual(probe);
  });

  it('aborts a probe that times out, and leaves an answered one alone', async () => {
    const aborted: Array<{ id: number; reason: string }> = [];
    const sent: PendingRequest[] = [];
    const probeRaw = previewProber({
      send: (request) => sent.push(request),
      abort: (id, reason) => aborted.push({ id, reason: reason.message }),
      nextId: () => sent.length + 1,
      timeoutMs: 10,
    });
    const answered = probeRaw('/a.dng');
    sent[0]!.onResponse({ type: 'previewProbe', id: 1, ok: true, probe });
    expect(await answered).toEqual(probe);
    expect(await probeRaw('/stuck.dng')).toBeNull();
    expect(aborted).toEqual([{ id: 2, reason: 'preview probe timed out' }]);
  });

  it('does not count a probe it never sent when the library is unavailable', async () => {
    const sent: PendingRequest[] = [];
    const probeRaw = previewProber({
      send: (request) => sent.push(request),
      nextId: () => {
        throw new Error('ffi-pool: raw-ffi dylib not available');
      },
      maxOutstanding: 1,
    });
    expect(() => probeRaw('/a.dng')).toThrow('not available');
    expect(() => probeRaw('/b.dng')).toThrow('not available');
    expect(sent).toHaveLength(0);
  });
});
