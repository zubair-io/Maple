import type { DownloadProgress } from '../addressing/library-source';

/**
 * Build the gated `onProgress` callback for a network read.
 *
 * Always returns a callback (never `undefined`). The callback arms a short
 * timer on its first event; the bar only becomes visible once the timer
 * fires (and only if the read is still in flight), so fast/LAN opens that
 * resolve before the timer never paint a bar. The known asset size is carried
 * through as `total` so the bar is determinate from the first painted frame.
 */
export function gatedProgressCallback(read: {
  knownSize: number | null;
  delayMs: number;
  stillReading: () => boolean;
  settled: () => Promise<unknown> | undefined;
  publish: (frame: DownloadProgress) => void;
}): (p: DownloadProgress) => void {
  let armed = false;
  let visible = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let latest: DownloadProgress = { loaded: 0, total: read.knownSize };

  const publish = () => {
    read.publish({ loaded: latest.loaded, total: latest.total ?? read.knownSize });
  };

  return (p: DownloadProgress) => {
    latest = { loaded: p.loaded, total: p.total ?? read.knownSize };
    if (visible) {
      publish();
      return;
    }
    if (!armed) {
      armed = true;
      timer = setTimeout(() => {
        if (!read.stillReading()) return;
        visible = true;
        publish();
      }, read.delayMs);
      // Stop the timer the moment the read settles. Handle BOTH outcomes on
      // this derived promise: `.finally()` would mirror a rejected HTTP
      // read into an otherwise-unobserved rejection even though the caller
      // correctly catches it and shows the retry overlay.
      void read.settled()?.then(
        () => clearTimeout(timer),
        () => clearTimeout(timer),
      );
    }
  };
}
