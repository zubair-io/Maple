import type { PendingRequest } from './ffi-pool-slots.ts';
import type { PreviewProbe } from './raw_ffi-protocol.ts';

export const PREVIEW_PROBE_TIMEOUT_MS = 2_000;
export const MAX_OUTSTANDING_PREVIEW_PROBES = 64;

/**
 * A stalled probe must cost the caller nothing: after `timeoutMs` it settles `null` (the caller
 * reserves by file size) and is aborted, so a probe stuck on an unreachable share releases the lane.
 * A probe queued behind other work is only dropped, so the probes waiting are capped.
 */
export function previewProber(deps: {
  send: (request: PendingRequest) => void;
  /** Frees the lane the probe holds: a probe stuck in a child would block everything behind it. */
  abort?: (id: number, reason: Error) => void;
  nextId: () => number;
  timeoutMs?: number;
  maxOutstanding?: number;
}): (rawPath: string) => Promise<PreviewProbe | null> {
  const timeoutMs = deps.timeoutMs ?? PREVIEW_PROBE_TIMEOUT_MS;
  const maxOutstanding = deps.maxOutstanding ?? MAX_OUTSTANDING_PREVIEW_PROBES;
  let outstanding = 0;
  return (rawPath) => {
    if (outstanding >= maxOutstanding) return Promise.resolve(null);
    const id = deps.nextId();
    outstanding++;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const answered = new Promise<PreviewProbe | null>((resolve) => {
      deps.send({
        id,
        post: (w) => w.postMessage({ type: 'previewProbe', id, rawPath }),
        onResponse: (msg) => {
          if (msg.type !== 'previewProbe') return false;
          resolve(msg.ok && msg.probe ? msg.probe : null);
          return true;
        },
        onError: () => resolve(null),
      });
    }).finally(() => {
      outstanding--;
      clearTimeout(timer);
    });
    const gaveUp = new Promise<null>((resolve) => {
      timer = setTimeout(() => {
        deps.abort?.(id, new Error('preview probe timed out'));
        resolve(null);
      }, timeoutMs);
    });
    return Promise.race([answered, gaveUp]);
  };
}
