import type { ImageEntry } from '../addressing/library-source';
import { siblingAddress } from '../addressing/maple-address';
import type { Asset } from '../models/asset';
import { sameStack, stackFromWire } from '../models/asset-stack';
import { shallowEqualByKeys } from './merge-by-id';

const ASSET_RENDER_KEYS: readonly (keyof Asset)[] = [
  'id',
  'folderId',
  'filename',
  'absPath',
  'rating',
  'flag',
  'colorLabel',
  // IPTC `keywords` is intentionally listed even though the field is an
  // array and `shallowEqualByKeys` does a `===` reference compare —
  // `setKeywords` rebuilds the list, so a new reference always means a
  // real change and reuse-prevention is correct. Without this entry the
  // folder-reload path would silently drop XMP-loaded keywords when an
  // unchanged asset is merged with its previous instance (#632).
  'keywords',
  'edited',
  'aspectRatio',
  'thumbnailGradient',
  'size',
  'mtime',
  'thumbVersion',
  'width',
  'height',
  'camera',
  'lens',
  'aperture',
  'shutter',
  'iso',
  'focalLength',
  'gps',
  'capturedAt',
];

const sameLivePhoto = (a: Asset['livePhoto'], b: Asset['livePhoto']): boolean =>
  a?.role === b?.role && a?.partnerId === b?.partnerId;

export const assetsEqualForRender = (a: Asset, b: Asset): boolean =>
  shallowEqualByKeys(a, b, ASSET_RENDER_KEYS) &&
  sameLivePhoto(a.livePhoto, b.livePhoto) &&
  sameStack(a.stack, b.stack);

/** Preserve the indexed fields already present in the Self-Hosted folder response. */
export function selfHostedAssetFromImage(img: ImageEntry, sourceId: string): Asset {
  return {
    id: img.address,
    filename: img.name,
    folderId: sourceId,
    rating: img.rating ?? 0,
    flag: img.flag ?? 'unflagged',
    colorLabel: img.colorLabel ?? null,
    edited: img.edited ?? false,
    thumbnailGradient: '',
    aspectRatio: img.width != null && img.height != null ? img.width / img.height : 3 / 2,
    ...(img.width != null ? { width: img.width } : {}),
    ...(img.height != null ? { height: img.height } : {}),
    ...(img.isVideo ? { isVideo: true as const } : {}),
    ...(img.livePhoto
      ? {
          livePhoto: {
            role: img.livePhoto.role,
            partnerId: siblingAddress(img.address, img.livePhoto.partner),
          },
        }
      : {}),
    ...(img.size != null ? { size: img.size } : {}),
    ...(img.thumbVersion ? { thumbVersion: img.thumbVersion } : {}),
    ...stackFromWire(img.stack),
    ...selfHostedCameraFields(img.exif),
    ...selfHostedExposureFields(img.exif),
    ...(img.exif?.gps ? { gps: { lat: img.exif.gps.lat, lon: img.exif.gps.lng } } : {}),
    ...(img.capturedAt ? { capturedAt: img.capturedAt } : {}),
  };
}

function selfHostedCameraFields(exif: ImageEntry['exif']): Partial<Asset> {
  return {
    ...(exif?.camera_model || exif?.camera_make
      ? { camera: exif.camera_model ?? exif.camera_make! }
      : {}),
    ...(exif?.lens ? { lens: exif.lens } : {}),
  };
}

function selfHostedExposureFields(exif: ImageEntry['exif']): Partial<Asset> {
  return {
    ...(exif?.aperture != null ? { aperture: `f/${exif.aperture}` } : {}),
    ...(exif?.shutter ? { shutter: exif.shutter } : {}),
    ...(exif?.iso != null ? { iso: exif.iso } : {}),
    ...(exif?.focal_length != null ? { focalLength: `${exif.focal_length}mm` } : {}),
  };
}
