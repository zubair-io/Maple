import { Injectable } from '@angular/core';
import type { AssetId } from '../../models/asset';
import type { PhotoSize } from './photo-rect';

/** Which screen showed the photo. */
export type PhotoFrameSource = 'viewer' | 'editor';

/** Where a photo sits in a window it is fitted to, whatever its pixel size. */
export interface PhotoFrameView {
  /** Its size on screen as a multiple of its fitted size; 1 is fit. */
  readonly zoom: number;
  /** CSS px from the centred position. */
  readonly x: number;
  readonly y: number;
}

/** The picture a screen was showing when the photo moved on to the next one. */
export interface PhotoFrame {
  readonly assetId: AssetId;
  readonly from: PhotoFrameSource;
  /** Null when the screen had no picture up yet: only its view carries over. */
  readonly image: HTMLCanvasElement | HTMLImageElement | null;
  readonly view: PhotoFrameView;
  /** The edits (as a sidecar) the picture shows. None for a picture that is
   * not known to show the photo's edits, such as a saved preview: it only
   * stands in until the next screen has its own. */
  readonly edits?: string | null;
  /** The size the photo was fitted by, so the next screen puts every edge on the
   * same pixel. */
  readonly extent?: PhotoSize | null;
}

/** A frame nobody claimed by now belongs to a screen that never opened. */
export const UNCLAIMED_FRAME_MS = 30_000;

/**
 * Carries one photo's picture, zoom and pan between a viewer and the editor,
 * so the photo stays put and stays sharp while the next screen loads its own.
 *
 * It holds at most one frame, for one photo. The next screen claims it, which
 * empties the slot and makes that screen responsible for letting it go.
 */
@Injectable({ providedIn: 'root' })
export class PhotoFrameHandoffService {
  private slot: PhotoFrame | null = null;
  private expiry: ReturnType<typeof setTimeout> | undefined;

  hand(frame: PhotoFrame): void {
    this.clear();
    this.slot = frame;
    this.expiry = setTimeout(() => this.clear(), UNCLAIMED_FRAME_MS);
  }

  /** Takes the frame of this photo left by `from`; another photo's is dropped. */
  claim(assetId: AssetId, from: PhotoFrameSource): PhotoFrame | null {
    const frame = this.slot;
    if (!frame || frame.from !== from) return null;
    this.clear();
    return frame.assetId === assetId ? frame : null;
  }

  private clear(): void {
    clearTimeout(this.expiry);
    this.slot = null;
  }
}
