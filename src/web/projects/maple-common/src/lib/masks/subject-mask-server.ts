// The server half of subject masks (#3300 slice 3): who is in the frame, and
// the R8 raster for a digest as a grayscale PNG. A server-backed host
// provides `SUBJECT_MASK_SERVER`; without one the token is `null`.
import { InjectionToken, type Injector } from '@angular/core';
import { firstValueFrom, type Observable } from 'rxjs';

/** One detected person: the recipe's `person` index plus its normalized,
 *  top-left-origin bounding box (for a future people picker; unused in v1). */
export interface DetectedPerson {
  person: number;
  bbox: { x: number; y: number; width: number; height: number };
}

/** The detect response: the server's model id (folded into every digest it
 *  names) plus the people it covers. Empty `persons` = nobody detected. */
export interface SubjectMaskDetection {
  model: string;
  persons: DetectedPerson[];
}

export interface SubjectMaskServer {
  detectPersons(assetKey: string): Observable<SubjectMaskDetection>;
  /** The digest's PNG bytes verbatim — the caller decodes (one decode site,
   *  shared with the cache path) and persists them. */
  fetchRasterBytes(digest: string): Observable<ArrayBuffer>;
}

export const SUBJECT_MASK_SERVER = new InjectionToken<SubjectMaskServer | null>(
  'SUBJECT_MASK_SERVER',
  { providedIn: 'root', factory: () => null },
);

function requireServer(injector: Injector): SubjectMaskServer {
  const server = injector.get(SUBJECT_MASK_SERVER);
  if (server === null) throw new Error('No subject-mask server is available.');
  return server;
}

/** Who is in the frame, per the server's segmentation stage. */
export async function detectServerSubjectMasks(
  injector: Injector,
  assetKey: string,
): Promise<SubjectMaskDetection> {
  return firstValueFrom(requireServer(injector).detectPersons(assetKey));
}

/** The digest's PNG bytes verbatim — the caller decodes and caches them. */
export async function fetchServerSubjectMaskRasterBytes(
  injector: Injector,
  digest: string,
): Promise<ArrayBuffer> {
  return firstValueFrom(requireServer(injector).fetchRasterBytes(digest));
}
