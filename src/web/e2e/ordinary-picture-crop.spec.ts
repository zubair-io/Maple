import { test, expect, type Page } from '@playwright/test';
import { openEditorTool } from './support/editor-rail';

// #6932: the editor opened a cropped JPEG or PNG uncropped, because only a RAW's
// develop ended on the geometry its export ends on. Every tool that places
// itself on the photo already allowed for the crop, so all of them sat wrong.

// Wide enough that no open panel covers a disc.
test.use({ viewport: { width: 1600, height: 900 } });

const WIDTH = 1200;
const HEIGHT = 800;
const CROP = { left: 0.2, top: 0.15, right: 0.8, bottom: 0.85 };
type Colour = readonly [number, number, number];
interface Point {
  x: number;
  y: number;
}
/** Discs drawn on the picture, by where they are on the whole frame. None is
 * red or gold, which the editor uses itself. */
const DISCS = {
  a: { x: 0.35, y: 0.35, colour: [220, 20, 220] },
  b: { x: 0.55, y: 0.35, colour: [20, 210, 210] },
  c: { x: 0.35, y: 0.65, colour: [40, 40, 230] },
  cutAway: { x: 0.06, y: 0.08, colour: [20, 200, 20] },
} as const satisfies Record<string, Point & { colour: Colour }>;
type Disc = keyof typeof DISCS;

async function picture(page: Page, type: string): Promise<Buffer> {
  const bytes = await page.evaluate(
    async ({ type, WIDTH, HEIGHT, discs }) => {
      const canvas = new OffscreenCanvas(WIDTH, HEIGHT);
      const ctx = canvas.getContext('2d')!;
      ctx.fillStyle = 'rgb(150 150 150)';
      ctx.fillRect(0, 0, WIDTH, HEIGHT);
      for (const { x, y, colour } of discs) {
        ctx.fillStyle = `rgb(${colour.join(' ')})`;
        ctx.beginPath();
        ctx.arc(x * WIDTH, y * HEIGHT, 24, 0, 2 * Math.PI);
        ctx.fill();
      }
      const blob = await canvas.convertToBlob({ type, quality: 1 });
      return Array.from(new Uint8Array(await blob.arrayBuffer()));
    },
    { type, WIDTH, HEIGHT, discs: Object.values(DISCS) },
  );
  return Buffer.from(bytes);
}

const sidecar = (attributes: string, children = '') =>
  Buffer.from(
    `<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:HasCrop="True" crs:CropLeft="${CROP.left}" crs:CropTop="${CROP.top}" crs:CropRight="${CROP.right}" crs:CropBottom="${CROP.bottom}" ${attributes}>${children}</rdf:Description></rdf:RDF></x:xmpmeta>`,
  );

async function open(page: Page, attributes: string, children?: string, type = 'image/jpeg') {
  await page.goto('/');
  const name = type === 'image/png' ? 'cropped.png' : 'cropped.jpg';
  await page
    .locator('input[type=file]')
    .first()
    .setInputFiles([
      { name, mimeType: type, buffer: await picture(page, type) },
      {
        name: 'cropped.xmp',
        mimeType: 'application/rdf+xml',
        buffer: sidecar(attributes, children),
      },
    ]);
  await page.waitForURL(/\/edit\/[0-9a-f-]+/, { timeout: 30_000 });
  await expect.poll(async () => (await discs(page)).a, { timeout: 60_000 }).not.toBeNull();
}

/** Where each disc is on the screen, from a screenshot; null when it is not shown. */
async function discs(page: Page): Promise<Record<Disc, Point | null>> {
  const wrap = (await page.locator('editor-image-canvas .canvas-wrap').first().boundingBox())!;
  const shot = await page.screenshot({ clip: wrap });
  const found = await page.evaluate(
    async ({ png, colours }) => {
      const blob = await (await fetch(`data:image/png;base64,${png}`)).blob();
      const bitmap = await createImageBitmap(blob);
      const ctx = new OffscreenCanvas(bitmap.width, bitmap.height).getContext('2d')!;
      ctx.drawImage(bitmap, 0, 0);
      const { data, width } = ctx.getImageData(0, 0, bitmap.width, bitmap.height);
      return colours.map((colour) => {
        const xs: number[] = [];
        const ys: number[] = [];
        for (let i = 0; i < data.length; i += 4) {
          // By which channels are high, so an exposure change or the veil over
          // Before does not lose it.
          const [r, g, b] = [data[i], data[i + 1], data[i + 2]];
          const top = Math.max(r, g, b);
          const low = Math.min(r, g, b);
          if (top - low < 25) continue;
          const mid = (top + low) / 2;
          if ([r, g, b].every((v, k) => v > mid === colour[k] > 120)) {
            xs.push((i / 4) % width);
            ys.push(Math.floor(i / 4 / width));
          }
        }
        // The middle one.
        const middle = (v: number[]) => v.sort((p, q) => p - q)[v.length >> 1] + 0.5;
        return xs.length < 1000 ? null : { x: middle(xs), y: middle(ys) };
      });
    },
    { png: shot.toString('base64'), colours: Object.values(DISCS).map((d) => [...d.colour]) },
  );
  return Object.fromEntries(Object.keys(DISCS).map((key, i) => [key, found[i]])) as Record<
    Disc,
    Point | null
  >;
}

const near = (at: Point | null, wanted: Point | null, px = 1.5) => {
  expect(at).not.toBeNull();
  expect(wanted).not.toBeNull();
  expect(Math.hypot(at!.x - wanted!.x, at!.y - wanted!.y)).toBeLessThan(px);
};

/** An overlay handle's centre, inside the canvas area. */
async function handle(page: Page, testId: string): Promise<Point> {
  const target = page.getByTestId(testId);
  await expect(target).toBeVisible();
  const wrap = (await page.locator('editor-image-canvas .canvas-wrap').first().boundingBox())!;
  const box = (await target.boundingBox())!;
  return { x: box.x + box.width / 2 - wrap.x, y: box.y + box.height / 2 - wrap.y };
}

/** Screen pixels per picture pixel, from two discs. */
const scaleOf = (at: Record<Disc, Point | null>) =>
  (at.b!.x - at.a!.x) / ((DISCS.b.x - DISCS.a.x) * WIDTH);

for (const type of ['image/jpeg', 'image/png']) {
  test(`a cropped ${type} opens cropped, and whole while its crop tool is open`, async ({
    page,
  }) => {
    await open(page, '', '', type);
    const cropped = await discs(page);
    expect(cropped.cutAway).toBeNull();

    await openEditorTool(page, 'Crop');
    await expect.poll(async () => (await discs(page)).cutAway).not.toBeNull();
    const whole = await discs(page);
    expect(scaleOf(whole)).toBeLessThan(scaleOf(cropped));

    await openEditorTool(page, 'Light');
    await expect.poll(async () => (await discs(page)).cutAway).toBeNull();
    const again = await discs(page);
    for (const key of ['a', 'b', 'c'] as const) near(again[key], cropped[key], 0.5);
  });
}

for (const [name, geometry] of [
  ['cropped', ''],
  ['cropped and straightened', 'crs:CropAngle="6"'],
  [
    'cropped, straightened and corrected',
    'crs:CropAngle="-4" crs:PerspectiveVertical="12" crs:PerspectiveRotate="3"',
  ],
] as const) {
  test(`a repair spot sits on its place in a ${name} JPEG`, async ({ page }) => {
    const spot = `<crs:RetouchAreas><rdf:Seq><rdf:li><rdf:Description crs:SpotType="heal" crs:SourceState="sourceSetExplicitly" crs:Method="circle" crs:SourceX="${DISCS.b.x}" crs:SourceY="${DISCS.b.y}" crs:Opacity="1" crs:Feather="0.5" crs:Seed="0"><crs:Masks><rdf:Seq><rdf:li crs:What="Mask/CircularGradient" crs:MaskValue="1" crs:X="${DISCS.c.x}" crs:Y="${DISCS.c.y}" crs:Radius="0.02" crs:Flow="1" crs:CenterWeight="0"/></rdf:Seq></crs:Masks></rdf:Description></rdf:li></rdf:Seq></crs:RetouchAreas>`;
    await open(page, geometry, spot);
    const at = await discs(page);
    await openEditorTool(page, 'Heal');
    near(await handle(page, 'retouch-spot-0'), at.c, 3);
  });
}

for (const angle of [0, 6]) {
  test(`a mask sits on its place in a JPEG cropped at ${angle} degrees`, async ({ page }) => {
    const { x, y } = DISCS.a;
    const mask = `<crs:CircularGradientBasedCorrections><rdf:Seq><rdf:li><rdf:Description crs:What="Correction" crs:CorrectionAmount="1" crs:CorrectionActive="True" crs:LocalExposure2012="-1"><crs:CorrectionMasks><rdf:Seq><rdf:li crs:What="Mask/CircularGradient" crs:MaskValue="1" crs:Top="${y - 0.12}" crs:Left="${x - 0.08}" crs:Bottom="${y + 0.12}" crs:Right="${x + 0.08}" crs:Angle="0" crs:Midpoint="50" crs:Roundness="0" crs:Feather="0" crs:Flipped="False"/></rdf:Seq></crs:CorrectionMasks></rdf:Description></rdf:li></rdf:Seq></crs:CircularGradientBasedCorrections>`;
    await open(page, `crs:CropAngle="${angle}"`, mask);
    const at = await discs(page);
    // Beside the disc and inside the mask, then as far from another disc.
    const beside = 50 * scaleOf(at);
    const grey = async (p: Point) => pixel(page, { x: p.x + beside, y: p.y });
    expect(await grey(at.a!)).toBeLessThan((await grey(at.c!)) - 15);

    await openEditorTool(page, 'Mask');
    await page.getByTestId('mask-row-0').click();
    near(await handle(page, 'mask-handle-radialCenter'), at.a, 3);
  });
}

test('before and after hold a cropped JPEG in place', async ({ page }) => {
  await open(page, 'crs:CropAngle="3"');
  const opened = await discs(page);
  const beside = 50 * scaleOf(opened);
  const grey = async (at: Point) => pixel(page, { x: at.x + beside, y: at.y });
  const original = await grey(opened.a!);

  // Before is the photo as it was opened, so the edit is made here.
  const slider = page.getByRole('slider', { name: 'Exposure', exact: true });
  const box = (await slider.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.35, box.y + box.height / 2, { steps: 5 });
  await page.mouse.up();
  await expect.poll(() => grey(opened.a!)).toBeLessThan(original - 30);
  const edited = await discs(page);

  await page.keyboard.press('b');
  // Disc a is left of the divider, on the original; disc c stays with it.
  await expect.poll(() => grey(edited.a!), { timeout: 60_000 }).toBeGreaterThan(original - 5);
  const compared = await discs(page);
  for (const key of ['a', 'b', 'c'] as const) near(compared[key], edited[key]);
  expect(compared.cutAway).toBeNull();
});

/** The green level at a point of the canvas area. */
async function pixel(page: Page, at: Point): Promise<number> {
  const wrap = (await page.locator('editor-image-canvas .canvas-wrap').first().boundingBox())!;
  const clip = {
    x: Math.round(wrap.x + at.x),
    y: Math.round(wrap.y + at.y),
    width: 1,
    height: 1,
  };
  const png = (await page.screenshot({ clip })).toString('base64');
  return page.evaluate(async (data) => {
    const bitmap = await createImageBitmap(
      await (await fetch(`data:image/png;base64,${data}`)).blob(),
    );
    const ctx = new OffscreenCanvas(1, 1).getContext('2d')!;
    ctx.drawImage(bitmap, 0, 0);
    return ctx.getImageData(0, 0, 1, 1).data[1];
  }, png);
}
