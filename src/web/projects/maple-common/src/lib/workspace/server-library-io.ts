import { InjectionToken, type WritableSignal } from '@angular/core';
import type { Observable } from 'rxjs';
import type { DownloadProgress } from '../addressing/library-source';
import type { WhiteBalanceBaseline } from '../editor/copy-paste/adjustment-transfer';

export interface ApiFolder {
  id: string;
  path: string;
  slug?: string;
  label: string;
  last_scan: string | null;
  file_count: number;
  created_at: string;
  /**
   * Whether the root is currently reachable on the server (#2892). Absent on
   * pre-upgrade servers — treat missing as connected.
   */
  connected?: boolean;
}

/** Lazy loaders call this so a richer list a concurrent `loadFolderTree()` landed is kept. */
export function adoptFoldersIfUnset(
  registered: WritableSignal<ApiFolder[]>,
  folders: ApiFolder[],
): void {
  if (registered().length === 0) registered.set(folders);
}

/** `GET/PUT /api/display/config`; a PUT carries only the fields it changes. */
export interface ApiDisplayConfig {
  show_hidden_images: boolean;
  /** The user's RAW+JPEG stacking preference (#5050): stack-aware clients send
   * `stack=1` when it is on. Older servers omit it; treat that as on. */
  stack_raw_jpeg?: boolean;
  stack_pair_ops_supported?: boolean;
}

export interface ApiHistogram {
  /** Unnormalised server-computed RGB bins; each channel has 256 entries. */
  r: number[];
  g: number[];
  b: number[];
}

/** Narrow server port consumed by shared library state. It deliberately owns
 * its DTOs instead of deriving its shape from the concrete Bun HTTP client. */
export interface ServerLibraryIo {
  listFolders(): Observable<ApiFolder[]>;
  registerFolder(folderPath: string): Observable<ApiFolder>;
  getThumb(assetId: string): Observable<Blob>;
  getRawBytes(
    assetId: string,
    onProgress?: (progress: DownloadProgress) => void,
  ): Observable<ArrayBuffer>;
  getHistogram(assetId: string): Observable<ApiHistogram>;
  getDisplayConfig(): Observable<ApiDisplayConfig>;
  /** Whether the signed-in user may browse and move files. A server without
   * per-user file access leaves this out, which means yes. */
  canBrowseFiles?(): boolean;
  /** The camera's as-shot white balance for the photo at `path`, which a
   * batch paste needs for photos the browser has not decoded. */
  getWhiteBalanceBaseline?(path: string): Observable<WhiteBalanceBaseline>;
}

export const SERVER_LIBRARY_IO = new InjectionToken<ServerLibraryIo | null>('SERVER_LIBRARY_IO');

/** Thumbnails and previews the server renders for an asset addressed by its
 * absolute path on the server's disk (libraries registered before addresses). */
export interface ServerPathMedia {
  getThumbBlobUrl(absPath: string): Promise<string>;
  getThumbBlob?(absPath: string): Promise<Blob | null>;
  getPreviewBlob(absPath: string): Promise<Blob | null>;
  clearThumbCache?(): void;
}

export const SERVER_PATH_MEDIA = new InjectionToken<ServerPathMedia | null>('SERVER_PATH_MEDIA', {
  providedIn: 'root',
  factory: () => null,
});
