import type { Asset } from '../../models/asset';
import { longDay, takenDay } from '../../state/photo-dates';

type CaptionFields = Pick<
  Asset,
  'camera' | 'focalLength' | 'aperture' | 'shutter' | 'iso' | 'capturedAt' | 'mtime'
>;

/** `X-T5 · 23 mm · f/8 · 1/500 · ISO 160 · Saturday 7 March`, without the
 * parts a photo doesn't say. */
export function viewerCaption(photo: CaptionFields): string {
  const day = takenDay(photo);
  return [
    photo.camera,
    photo.focalLength?.replace(/^([\d.]+)\s*mm$/, (_, mm) => `${Math.round(Number(mm))} mm`),
    photo.aperture,
    photo.shutter,
    photo.iso === undefined ? undefined : `ISO ${photo.iso}`,
    day ? longDay(day) : undefined,
  ]
    .filter(Boolean)
    .join(' · ');
}
