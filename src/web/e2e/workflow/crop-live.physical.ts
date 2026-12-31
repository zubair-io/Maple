import { expect, test, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { downsample, openGpuCanvas, waitForGpuCanvas, type Layout } from './physical-canvas';

const filename = 'test_0013.DNG'; // Physical Rotate90 RAW, 4032 × 3024 sensor.
const rect = { left: 0.15, top: 0.1, right: 0.85, bottom: 0.7 };
const cases = [
  { name: 'rectangle', crop: { ...rect, angle: 0 } },
  { name: 'quarter turn', crop: { ...rect, angle: 90 } },
  { name: 'free angle', crop: { ...rect, angle: 5 } },
  {
    name: 'free angle over perspective',
    crop: { ...rect, angle: 5 },
    perspective: { perspectiveVertical: 20, perspectiveRotate: 2 },
  },
];

type Frame = { w: number; h: number };
const ui = (page: Page) => ({
  mount: (gpu: boolean, folder?: string) =>
    page.evaluate(
      ({ filename, gpu, folder }) =>
        Reflect.get(window, 'autoFitStatusUI').mount([filename], folder, gpu),
      { filename, gpu, folder },
    ),
  geometry: (patch: object) =>
    page.evaluate(
      (patch) => Reflect.get(window, 'autoFitStatusUI').geometry(patch, 'exposure'),
      patch,
    ),
  dispose: () => page.evaluate(() => Reflect.get(window, 'autoFitStatusUI').dispose()),
  layout: () =>
    page.evaluate(() => Reflect.get(window, 'autoFitStatusUI').layout() as Layout | undefined),
  painted: () =>
    page.evaluate(() => Reflect.get(window, 'autoFitStatusUI').painted() as Frame | undefined),
  colorSpace: () =>
    page.evaluate(() => Reflect.get(window, 'autoFitStatusUI').colorSpace() as string),
});

test('live WebGPU canvas presents the cropped upright frame the CPU path paints', async ({
  page,
}) => {
  test.setTimeout(480000);
  const { bytes, folder } = await openGpuCanvas(page, filename);
  const harness = ui(page);

  const uncropped = await backing(page);
  const tag = await harness.colorSpace();
  const report: object[] = [];
  for (const { name, crop, perspective } of cases) {
    await harness.geometry({ crop, ...perspective });
    const live = await backing(page);
    const gpu = await downsample(page, 'canvas[data-gpu-live]');
    const presented = await harness.painted();
    expect(presented, name).toEqual({ w: live.width, h: live.height });
    expect(live, name).not.toEqual(uncropped);
    expect(await harness.colorSpace(), `${name}: canvas colour space after resize`).toBe(tag);
    await harness.dispose();

    await harness.mount(false, folder);
    const aspect = async () => {
      const frame = await harness.painted();
      return frame ? frame.w / frame.h : 0;
    };
    await expect
      .poll(aspect, { message: `${name}: CPU aspect`, timeout: 120000 })
      .toBeCloseTo(live.width / live.height, 2);
    const cpuFrame = (await harness.painted())!;
    const cpu = await downsample(
      page,
      'editor-image-canvas .canvas-wrap > canvas:not([data-gpu-live])',
      (await harness.layout())!,
    );
    const difference =
      cpu.reduce((sum, value, i) => sum + (i % 4 === 3 ? 0 : Math.abs(value - gpu[i])), 0) /
      (64 * 64 * 3);
    report.push({ name, gpu: live, cpu: cpuFrame, meanAbsDifference: difference });
    expect(difference, `${name}: coarse spatial agreement`).toBeLessThan(8);
    await harness.dispose();
    await harness.mount(true, folder);
    await waitForGpuCanvas(page);
  }

  await harness.geometry({
    crop: { left: 0, top: 0, right: 1, bottom: 1, angle: 0 },
    perspectiveVertical: 0,
    perspectiveRotate: 0,
  });
  expect(await backing(page), 'clearing the crop restores the full frame').toEqual(uncropped);
  console.log(JSON.stringify({ uncropped, report }));
  await harness.dispose();
  expect(readFileSync(resolve('../../test-fixtures/raws', filename))).toEqual(bytes);
});

// Dehaze renders a cropped photo whole, at the canvas's size (#6933).
test('a cropped photo keeps its place and size when its picture is replaced', async ({ page }) => {
  test.setTimeout(240000);
  await openGpuCanvas(page, filename);
  const harness = ui(page);
  /** The picture's own size once the page shows it: the canvas follows the render by some frames. */
  const shown = async () => {
    const painted = (await harness.painted())!;
    await expect
      .poll(() => backing(page), { timeout: 10000 })
      .toEqual({ width: painted.w, height: painted.h });
    return painted;
  };
  for (const side of [0.4, 0.2]) {
    const crop = { left: 0.15, top: 0.1, right: 0.15 + side, bottom: 0.1 + side, angle: 0 };
    await harness.geometry({ crop, dehaze: 0 });
    const sharp = await shown();
    const places = await watchPlace(page);
    await harness.geometry({ dehaze: 30 });
    const whole = await shown();
    await harness.geometry({ dehaze: 0 });
    expect(await shown(), `${side}: sharp again`).toEqual(sharp);
    expect(sharp.w, `${side}: the kept part has more pixels`).toBeGreaterThan(whole.w);
    const seen = await places();
    expect(seen.sizes, `${side}: both pictures were watched`).toBeGreaterThan(1);
    expect(seen.places, `${side}: the photo's one place`).toHaveLength(1);
    console.log(JSON.stringify({ side, sharp, whole, ...seen }));
  }
  await harness.dispose();
});

/** Records the canvas's box on every frame until the returned function is called. */
async function watchPlace(page: Page) {
  await page.evaluate(() => {
    const places = new Set<string>();
    const sizes = new Set<number>();
    const watch = { places, sizes, frames: 0, on: true };
    Reflect.set(window, 'placeWatch', watch);
    const look = () => {
      const canvas = document.querySelector<HTMLCanvasElement>('canvas[data-gpu-live]')!;
      const { left, top, width, height } = canvas.getBoundingClientRect();
      places.add([left, top, width, height].join(' '));
      sizes.add(canvas.width);
      watch.frames += 1;
      if (watch.on) requestAnimationFrame(look);
    };
    look();
  });
  return () =>
    page.evaluate(() => {
      const watch = Reflect.get(window, 'placeWatch');
      watch.on = false;
      return {
        places: [...watch.places] as string[],
        sizes: watch.sizes.size as number,
        frames: watch.frames as number,
      };
    });
}

async function backing(page: Page) {
  return page
    .locator('canvas[data-gpu-live]')
    .evaluate((canvas: HTMLCanvasElement) => ({ width: canvas.width, height: canvas.height }));
}
