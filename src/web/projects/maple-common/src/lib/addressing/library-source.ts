// LibrarySource — strategy interface for accessing library contents.
//
// Two implementations:
//   - HttpLibrarySource (Self-Hosted): calls the M1 API routes.
//   - FsAccessLibrarySource (Hosted): walks FileSystemDirectoryHandles locally.
//
// Consumers inject LIBRARY_SOURCE and call the interface; the concrete impl
// is provided at the app level based on the backend flag.

import { InjectionToken } from '@angular/core';
import type { MapleAddress } from './maple-address';
import type { StackWire } from '../models/asset-stack';
import type { ColorLabelValue } from '../models/color-label';

/**
 * Download progress for a byte fetch. `total` is the known size in bytes
 * (Content-Length, or a caller-supplied FS-listing `size` fallback) or
 * `null` when the length is genuinely unknown — keep the bar indeterminate
 * in that case.
 */
export interface DownloadProgress {
  loaded: number;
  total: number | null;
}

/** A sub-folder entry returned by `LibrarySource.listFolder`. */
export interface LibraryFolderEntry {
  name: string;
  address: string;
}

export interface ImageEntry {
  name: string;
  address: string;
  mapleId: string | null;
  indexed: boolean;
  /** File size in bytes from the folder walk. */
  size?: number;
  /** Canonical on-disk XMP culling, available before the photo is opened. */
  edited?: boolean;
  rating?: number;
  flag?: 'pick' | 'reject';
  colorLabel?: ColorLabelValue;
  width?: number;
  height?: number;
  capturedAt?: string;
  /** Indexed camera metadata supplied by the Self-Hosted folder endpoint. */
  exif?: {
    camera_make?: string | null;
    camera_model?: string | null;
    lens?: string | null;
    aperture?: number | null;
    shutter?: string | null;
    iso?: number | null;
    focal_length?: number | null;
    gps?: { lat: number; lng: number } | null;
  } | null;
  /** True when the asset is a video container. Used for grid badge. */
  isVideo?: boolean;
  /** One half of a paired Live Photo; `partner` is the other half's filename in the same folder. */
  livePhoto?: { role: 'still' | 'clip'; partner: string };
  /** RAW primary only: the same-stem JPEG the API folded into this entry. */
  stack?: StackWire;
  /** Self-Hosted: names the current on-disk thumb; a thumb URL carrying it is cached immutably. */
  thumbVersion?: string;
}

export interface FolderListing {
  address: string;
  parent: string | null;
  folders: LibraryFolderEntry[];
  images: ImageEntry[];
}

export interface LibrarySource {
  listFolder(a: MapleAddress): Promise<FolderListing>;
  /**
   * Fetch an image's original bytes as a Blob. Pass `onProgress` to receive
   * download-progress frames as the body streams in — HttpLibrarySource wires
   * them to the editor's open-progress overlay so a slow Self-Hosted fetch of a
   * 100MP RAW doesn't look hung. FsAccessLibrarySource reads a local file
   * handle (effectively instant) and ignores the callback.
   */
  imageBlob(a: MapleAddress, onProgress?: (p: DownloadProgress) => void): Promise<Blob>;
  /**
   * Fetch the thumbnail (AVIF) / preview (JPEG) for an image address as a
   * Blob. The CALLER owns the object-URL lifecycle (create + revoke) — see
   * LibraryCache.ThumbLruCache. Returning a Blob (not a blob: URL string)
   * keeps revocation explicit and lets Self-Hosted fetch via HttpClient so the
   * bearer token is attached (the /api/thumb|preview routes are bearer-only;
   * a bare <img src> would 401).
   */
  thumbBlob(a: MapleAddress, thumbVersion?: string): Promise<Blob | null>;
  previewBlob(a: MapleAddress): Promise<Blob | null>;
}

export const LIBRARY_SOURCE = new InjectionToken<LibrarySource>('LIBRARY_SOURCE');
