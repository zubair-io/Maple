import { beforeEach, describe, expect, it } from 'vitest';
import { TestBed } from '@angular/core/testing';
import { defaultAdjustmentModel, isDefaultAdjustment } from '../models/adjustment-model';
import { XmpParserService } from './xmp-parser.service';
import { XmpSerializerService } from './xmp-serializer.service';

const CROP =
  'crs:HasCrop="True" crs:CropTop="0.1" crs:CropLeft="0.1" crs:CropBottom="0.9" crs:CropRight="0.9"';
const PAPP = 'xmlns:papp="http://ns.justmaple.app/photo/1.0/"';

const sidecar = (attributes: string) => `<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" ${attributes}/>
  </rdf:RDF>
</x:xmpmeta>`;

describe('papp:LensFrameVersion (#6836)', () => {
  let parser: XmpParserService;
  let serializer: XmpSerializerService;

  beforeEach(() => {
    parser = TestBed.inject(XmpParserService);
    serializer = TestBed.inject(XmpSerializerService);
  });

  const read = (attributes: string) => {
    const { model, passthrough } = parser.parseAdjustmentModel(sidecar(attributes));
    return { model: { ...defaultAdjustmentModel(), ...model }, passthrough };
  };
  const stampOf = (xml: string) => /papp:LensFrameVersion="(\d)"/.exec(xml)?.[1];

  it('keeps the framing an older Maple crop was drawn on, also while the crop is lifted', () => {
    const { model, passthrough } = read(`${PAPP} papp:Profile="Auto" ${CROP}`);
    expect(model.lensFrameLegacy).toBe(true);
    const saved = serializer.serialize(model, passthrough);
    expect(stampOf(saved)).toBe('1');
    expect(parser.parseAdjustmentModel(saved).model.lensFrameLegacy).toBe(true);
    const lifted = { ...model, crop: defaultAdjustmentModel().crop };
    expect(stampOf(serializer.serialize(lifted, passthrough))).toBe('1');
  });

  it.each([
    ['a stamped crop', `${PAPP} papp:LensFrameVersion="2" ${CROP}`],
    ['a Lightroom crop', CROP],
  ])('gives %s the current framing and says so', (_, attributes) => {
    const { model, passthrough } = read(attributes);
    expect(model.lensFrameLegacy).toBe(false);
    expect(stampOf(serializer.serialize(model, passthrough))).toBe('2');
  });

  it('leaves a picture with nothing placed on it unstamped', () => {
    const { model, passthrough } = read(`${PAPP} crs:Exposure2012="+1.00"`);
    expect(model.lensFrameLegacy).toBe(false);
    expect(stampOf(serializer.serialize(model, passthrough))).toBeUndefined();
  });

  it('counts removals this editor only carries through', () => {
    expect(read(`${PAPP} papp:InpaintRemovals="[{}]"`).model.lensFrameLegacy).toBe(true);
    expect(read(`${PAPP} papp:InpaintRemovals="[]"`).model.lensFrameLegacy).toBe(false);
  });

  it('is parse state, not an edit', () => {
    expect(isDefaultAdjustment({ ...defaultAdjustmentModel(), lensFrameLegacy: true })).toBe(true);
  });
});
