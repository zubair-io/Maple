import { expect, test } from '../support/production-test';

test('production Browse exposes only the app-provided capability surface', async ({ page }) => {
  const apiRequests: string[] = [];
  page.on('request', (request) => {
    if (new URL(request.url()).pathname.startsWith('/api/')) apiRequests.push(request.url());
  });
  await page.goto('/browse');
  await page.waitForLoadState('networkidle');

  await expect(page.getByRole('button', { name: 'Open folder' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Add folder' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Timeline' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: /Import folder/ })).toHaveCount(0);
  await expect(page.getByRole('group', { name: 'View mode' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Edit metadata' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Merge to panorama' })).toHaveCount(0);
  expect(apiRequests).toEqual([]);
});
