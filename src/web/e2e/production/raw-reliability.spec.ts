import { RESOLVED_PREVIEW_SELECTOR } from '../support/preview-surface';
import type { Locator, Page } from '@playwright/test';
import { test, expect } from '../support/production-test';
import {
  readProductionFixtureManifest,
  verifyStagedRawHashes,
} from '../support/production-fixtures';
import { installProductionFolderPicker } from '../support/production-folder-picker';
import { renderedPixelSample } from '../support/rendered-pixels';

// This spec injects a real one-shot /api/image failure. Playwright cannot
// route requests owned by a service worker, whose install/update/offline
// contract has its own production suite. Keep the fault injection observable
// at the browser network boundary here.
test.use({ serviceWorkers: 'block' });

const X3F = 'test_0016.X3F';

async function expectImageLoaded(image: Locator): Promise<void> {
  await expect(image).toBeVisible({ timeout: 90_000 });
  await expect
    .poll(() => image.evaluate((node: HTMLImageElement) => node.naturalWidth), {
      timeout: 90_000,
    })
    .toBeGreaterThan(0);
}

async function expectNonblankPixels(locator: Locator): Promise<void> {
  await expect(locator).toBeVisible({ timeout: 90_000 });
  await expect
    .poll(async () => (await renderedPixelSample(locator)).lumaRange, { timeout: 90_000 })
    .toBeGreaterThan(16);
  const stats = await renderedPixelSample(locator);
  expect(stats.opaquePixels, 'rendered surface must contain visible pixels').toBeGreaterThan(0);
  expect(
    stats.lumaRange,
    'rendered surface must contain photographic, nonblank pixels',
  ).toBeGreaterThan(16);
}

async function openPreview(page: Page, filename: string): Promise<Locator> {
  await page.getByRole('button', { name: filename, exact: true }).click();
  await expect(page).toHaveURL(/\/view\//);
  const preview = page.locator(RESOLVED_PREVIEW_SELECTOR);
  await expectImageLoaded(preview);
  await expectNonblankPixels(preview);
  return preview;
}

async function openEditor(page: Page): Promise<Locator> {
  const dismissLanBanner = page.getByRole('button', { name: 'Dismiss', exact: true });
  if (await dismissLanBanner.isVisible()) await dismissLanBanner.click();
  await page.getByRole('button', { name: 'Edit', exact: true }).click();
  await expect(page).toHaveURL(/\/edit\//);
  await expect(page.getByText('Decoding RAW...', { exact: true })).toHaveCount(0, {
    timeout: 90_000,
  });
  // Descendant canvases also include the transparent mask tint overlay.
  const canvas = page.locator('editor-image-canvas .canvas-wrap > canvas:visible').last();
  await expectNonblankPixels(canvas);
  return canvas;
}

test('Hosted renders the X3F thumbnail, preview, and editor in installed Chrome', async ({
  page,
}, testInfo) => {
  test.skip(testInfo.project.name !== 'chrome-hosted');
  test.setTimeout(300_000);
  const manifest = await readProductionFixtureManifest();
  await installProductionFolderPicker(page, manifest.freshFolder);

  await page.goto('/');
  await page.getByRole('button', { name: /open a folder/i }).click();
  const tile = page.getByRole('button', { name: X3F, exact: true });
  await expect(tile).toBeVisible({ timeout: 90_000 });
  await expectImageLoaded(tile.locator('img'));
  await openPreview(page, X3F);
  await openEditor(page);
  await verifyStagedRawHashes(manifest);
});
