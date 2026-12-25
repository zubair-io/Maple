import { expect, it } from 'vitest';
import { viewerCaption } from './viewer-caption';

it('writes the camera line in the order the design reads it', () => {
  expect(
    viewerCaption({
      camera: 'X-T5',
      focalLength: '23.4mm',
      aperture: 'f/8',
      shutter: '1/500',
      iso: 160,
      capturedAt: '2026-03-07T09:12:00',
    }),
  ).toBe('X-T5 · 23 mm · f/8 · 1/500 · ISO 160 · Saturday 7 March');
});

it('leaves out what a photo does not say', () => {
  expect(viewerCaption({ iso: 400 })).toBe('ISO 400');
  expect(viewerCaption({})).toBe('');
});
