// Release-build UI stall log for the web shells (#6467).
//
// The Long Animation Frames API reports every frame over 50 ms with the
// scripts that ran in it; frames of 250 ms or more are kept as stalls (see
// `UiStallRecorder`). Each new stall is logged once with a `[stall]` prefix
// and the last 200 stay readable from the console through
// `mapleDiagnostics.stalls()` for a problem report. Setting
// `localStorage['maple.frameLog'] = '1'` also records every frame interval,
// read through `mapleDiagnostics.frameIntervals()`.

import { Injectable } from '@angular/core';
import {
  FrameIntervalRing,
  UiStallRecorder,
  VisibilitySpans,
  type LongFrame,
  type StallRecord,
} from './ui-stall-recorder';

const FRAME_LOG_KEY = 'maple.frameLog';
const FRAME_LOG_CAPACITY = 3_600;

interface MapleDiagnostics {
  stalls(): readonly StallRecord[];
  frameIntervals(): number[];
}

@Injectable({ providedIn: 'root' })
export class UiStallLogService {
  private recorder: UiStallRecorder | null = null;
  private frameRing: FrameIntervalRing | null = null;

  /** Starts observing. Safe to call more than once; a no-op where the API is missing. */
  // fallow-ignore-next-line unused-class-member
  start(): void {
    if (this.recorder || typeof PerformanceObserver === 'undefined') return;
    if (!PerformanceObserver.supportedEntryTypes?.includes('long-animation-frame')) return;
    const visibility = new VisibilitySpans(
      document.visibilityState === 'hidden',
      performance.now(),
    );
    document.addEventListener('visibilitychange', () =>
      visibility.change(document.visibilityState === 'hidden', performance.now()),
    );
    const recorder = new UiStallRecorder(visibility);
    this.recorder = recorder;
    new PerformanceObserver((list) => {
      for (const entry of list.getEntries()) {
        const stall = recorder.add(entry as unknown as LongFrame);
        if (stall) console.warn('[stall]', stall.tag, `${Math.round(stall.duration)} ms`, stall);
      }
    }).observe({ type: 'long-animation-frame', buffered: true });
    if (localStorage.getItem(FRAME_LOG_KEY) === '1') this.startFrameLog();
    const diagnostics: MapleDiagnostics = {
      stalls: () => recorder.records(),
      frameIntervals: () => this.frameRing?.values() ?? [],
    };
    (globalThis as { mapleDiagnostics?: MapleDiagnostics }).mapleDiagnostics = diagnostics;
  }

  private startFrameLog(): void {
    const ring = new FrameIntervalRing(FRAME_LOG_CAPACITY);
    this.frameRing = ring;
    const tick = (previous: number) => (now: number) => {
      ring.push(now - previous);
      requestAnimationFrame(tick(now));
    };
    requestAnimationFrame((first) => requestAnimationFrame(tick(first)));
  }
}
