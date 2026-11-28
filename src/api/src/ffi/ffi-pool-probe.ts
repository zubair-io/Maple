import type { PendingRequest } from './ffi-pool-slots.ts';
import type { PreviewProbe } from './raw_ffi-protocol.ts';

export const PREVIEW_PROBE_TIMEOUT_MS = 2_000;
export const MAX_OUTSTANDING_PREVIEW_PROBES = 64;

/**
 * A stalled probe must cost the caller nothing: it settles `null` after `timeoutMs` and the caller
 * reserves by file size. The child still answers a late probe, so the probes in flight are capped.
 */
export function previewProber(deps: {
  send: (request: PendingRequest) => void;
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
      timer = setTimeout(() => resolve(null), timeoutMs);
    });
    return Promise.race([answered, gaveUp]);
  };
}
