// Pins the layer equality the mask session uses to skip unchanged layers: every field of every
// mask kind, the brush shortcut that trusts a digest over the dab array, and nested groups.

import type {
  BrushDab,
  LocalAdjustment,
  LocalMask,
  MaskComponent,
  RangeRefinement,
} from '../../models/local-adjustment';
import { isSameLayer } from './mask-equality';

const layer = (mask: LocalMask, extra: Partial<LocalAdjustment> = {}): LocalAdjustment => ({
  mask,
  adjustments: {},
  ...extra,
});

const same = (a: LocalMask, b: LocalMask): boolean => isSameLayer(layer(a), layer(b));

const dab = (x: number): BrushDab => ({
  center: { x, y: 0.5 },
  radius: 0.05,
  feather: 0.5,
  weight: 0.5,
  erase: false,
});

const linear = (over: Record<string, unknown> = {}): LocalMask =>
  ({
    kind: 'linear',
    start: { x: 0.1, y: 0.2 },
    end: { x: 0.8, y: 0.9 },
    feather: 0.5,
    ...over,
  }) as LocalMask;

const radial = (over: Record<string, unknown> = {}): LocalMask =>
  ({
    kind: 'radial',
    center: { x: 0.5, y: 0.5 },
    radii: { x: 0.2, y: 0.3 },
    angle: 0.1,
    feather: 0.4,
    invert: false,
    ...over,
  }) as LocalMask;

const brush = (over: Record<string, unknown> = {}): LocalMask =>
  ({
    kind: 'brush',
    dabs: [dab(0.1), dab(0.2)],
    digest: 'aaaaaaaaaaaaaaaa',
    rasterId: 3,
    ...over,
  }) as LocalMask;

const bitmap = (rasterId: number): LocalMask =>
  ({
    kind: 'bitmap',
    rasterId,
    recipe: {
      person: 0,
      facialSkin: true,
      bodySkin: false,
      model: 'm/1',
      digest: 'bbbbbbbbbbbbbbbb',
    },
  }) as LocalMask;

const component = (mask: LocalMask, over: Partial<MaskComponent> = {}): MaskComponent =>
  ({ mask, combine: 'add', invert: false, ...over }) as MaskComponent;

const group = (components: MaskComponent[], over: Record<string, unknown> = {}): LocalMask =>
  ({ kind: 'group', components, opacity: 1, invert: false, ...over }) as LocalMask;

const range = (over: Partial<RangeRefinement> = {}): RangeRefinement =>
  ({
    kind: 'color',
    hueDeg: 120,
    hueHalfWidthDeg: 30,
    chromaMin: 0.1,
    lMin: 0.2,
    lMax: 0.9,
    feather: 0.5,
    ...over,
  }) as RangeRefinement;

describe('isSameLayer', () => {
  it('is true for the same object and for equal copies of every mask kind', () => {
    const one = layer(linear());
    expect(isSameLayer(one, one)).toBe(true);
    expect(same(linear(), linear())).toBe(true);
    expect(same(radial(), radial())).toBe(true);
    expect(same(brush(), brush())).toBe(true);
    expect(same(bitmap(4), bitmap(4))).toBe(true);
    expect(same({ kind: 'everywhere' }, { kind: 'everywhere' })).toBe(true);
    expect(same(group([component(linear())]), group([component(linear())]))).toBe(true);
  });

  it('is false across mask kinds', () => {
    expect(same(linear(), radial())).toBe(false);
    expect(same({ kind: 'everywhere' }, bitmap(0))).toBe(false);
    expect(same(group([]), { kind: 'everywhere' })).toBe(false);
  });

  it('compares every linear field', () => {
    const changes = [
      { start: { x: 0.11, y: 0.2 } },
      { start: { x: 0.1, y: 0.21 } },
      { end: { x: 0.81, y: 0.9 } },
      { end: { x: 0.8, y: 0.91 } },
      { feather: 0.51 },
    ];
    expect(changes.map((change) => same(linear(), linear(change)))).toEqual(
      changes.map(() => false),
    );
  });

  it('compares every radial field', () => {
    const changes = [
      { center: { x: 0.51, y: 0.5 } },
      { center: { x: 0.5, y: 0.51 } },
      { radii: { x: 0.21, y: 0.3 } },
      { radii: { x: 0.2, y: 0.31 } },
      { angle: 0.11 },
      { feather: 0.41 },
      { invert: true },
    ];
    expect(changes.map((change) => same(radial(), radial(change)))).toEqual(
      changes.map(() => false),
    );
  });

  it('compares a bitmap by its raster id only', () => {
    expect(same(bitmap(4), bitmap(5))).toBe(false);
    const other = bitmap(4) as Extract<LocalMask, { kind: 'bitmap' }>;
    other.recipe = { ...other.recipe, person: 9 };
    expect(same(bitmap(4), other)).toBe(true);
  });

  it('compares a brush by raster id, digest and dab count', () => {
    expect(same(brush(), brush({ rasterId: 4 }))).toBe(false);
    expect(same(brush(), brush({ digest: 'cccccccccccccccc' }))).toBe(false);
    expect(same(brush(), brush({ dabs: [dab(0.1)] }))).toBe(false);
  });

  it('trusts a brush digest over the dab array contents', () => {
    expect(same(brush(), brush({ dabs: [dab(0.7), dab(0.9)] }))).toBe(true);
  });

  it('needs the same dab array when a brush has no digest yet, unless it is empty', () => {
    const dabs = [dab(0.1), dab(0.2)];
    expect(same(brush({ digest: '', dabs }), brush({ digest: '', dabs }))).toBe(true);
    expect(same(brush({ digest: '', dabs }), brush({ digest: '', dabs: [...dabs] }))).toBe(false);
    expect(same(brush({ digest: '', dabs: [] }), brush({ digest: '', dabs: [] }))).toBe(true);
  });

  it('compares a group by opacity, invert, length and each component in order', () => {
    const base = () => [component(linear()), component(radial(), { combine: 'subtract' })];
    expect(same(group(base()), group(base()))).toBe(true);
    expect(same(group(base()), group(base(), { opacity: 0.5 }))).toBe(false);
    expect(same(group(base()), group(base(), { invert: true }))).toBe(false);
    expect(same(group(base()), group([component(linear())]))).toBe(false);
    expect(same(group(base()), group([...base()].reverse()))).toBe(false);
    expect(
      same(group(base()), group([component(linear()), component(radial(), { combine: 'add' })])),
    ).toBe(false);
    expect(
      same(
        group(base()),
        group([
          component(linear(), { invert: true }),
          component(radial(), { combine: 'subtract' }),
        ]),
      ),
    ).toBe(false);
    expect(
      same(
        group(base()),
        group([component(linear({ feather: 0.9 })), component(radial(), { combine: 'subtract' })]),
      ),
    ).toBe(false);
  });

  it('compares the group slot, the adjustments and the range before the mask', () => {
    const mask = linear();
    expect(isSameLayer(layer(mask, { xmpGroupSlot: 1 }), layer(mask, { xmpGroupSlot: 2 }))).toBe(
      false,
    );
    expect(isSameLayer(layer(mask, { xmpGroupSlot: 1 }), layer(mask))).toBe(false);
    expect(
      isSameLayer(
        layer(mask, { adjustments: { exposure: 1 } }),
        layer(mask, { adjustments: { exposure: 1 } }),
      ),
    ).toBe(true);
    expect(
      isSameLayer(
        layer(mask, { adjustments: { exposure: 1 } }),
        layer(mask, { adjustments: { exposure: 2 } }),
      ),
    ).toBe(false);
    expect(
      isSameLayer(
        layer(mask, { adjustments: { exposure: 1 } }),
        layer(mask, { adjustments: { exposure: 1, contrast: 0 } }),
      ),
    ).toBe(false);
    expect(
      isSameLayer(
        layer(mask, { adjustments: { exposure: 1 } }),
        layer(mask, { adjustments: { contrast: 1 } }),
      ),
    ).toBe(false);
  });

  it('compares every range field, and a missing range only equals a missing range', () => {
    const mask = linear();
    const withRange = (value?: RangeRefinement) => layer(mask, { range: value });
    expect(isSameLayer(withRange(), withRange())).toBe(true);
    expect(isSameLayer(withRange(range()), withRange(range()))).toBe(true);
    expect(isSameLayer(withRange(range()), withRange())).toBe(false);
    expect(isSameLayer(withRange(), withRange(range()))).toBe(false);
    const changes: Array<Partial<RangeRefinement>> = [
      { kind: 'luminance' } as unknown as Partial<RangeRefinement>,
      { hueDeg: 121 },
      { hueHalfWidthDeg: 31 },
      { chromaMin: 0.2 },
      { lMin: 0.3 },
      { lMax: 0.8 },
      { feather: 0.6 },
    ];
    expect(
      changes.map((change) => isSameLayer(withRange(range()), withRange(range(change)))),
    ).toEqual(changes.map(() => false));
  });
});
