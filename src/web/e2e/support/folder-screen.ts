import type { Locator, Page } from '@playwright/test';

/** Opens More on the folder screen, walks into its submenus by name, and
 * leaves the last row to the caller to check or click. */
export async function moreRow(page: Page, ...path: string[]): Promise<Locator> {
  await page.getByRole('button', { name: 'More', exact: true }).click();
  for (const name of path.slice(0, -1)) {
    await page.getByRole('menuitem', { name, exact: true }).hover();
  }
  return page.getByRole('menuitem', { name: path[path.length - 1], exact: true });
}

export async function chooseFromMore(page: Page, ...path: string[]): Promise<void> {
  await (await moreRow(page, ...path)).click();
}
