import type { Page } from '@playwright/test';

const RAIL = ['Light', 'Color', 'Effects', 'Detail', 'Crop'];

/** Open a tool from the editor's rail, or from its More menu when the rail has
 * no button for it. A tool that is already open stays open. */
export async function openEditorTool(page: Page, name: string): Promise<void> {
  const rail = page.getByRole('toolbar', { name: 'Editor tools' });
  if (!RAIL.includes(name)) {
    await rail.getByRole('button', { name: 'More tools', exact: true }).click();
    await page.getByRole('menuitem', { name, exact: true }).click();
    return;
  }
  const button = rail.getByRole('button', { name, exact: true });
  if ((await button.getAttribute('aria-pressed')) !== 'true') await button.click();
}

/** Run an entry of the editor's own More menu, such as Export or Info. */
export async function runEditorAction(page: Page, name: string): Promise<void> {
  await page.getByTestId('editor-shell-more').click();
  await page.getByRole('menuitem', { name, exact: true }).click();
}
