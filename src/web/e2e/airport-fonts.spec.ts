import { expect, test } from '@playwright/test';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { compileString } from 'sass';

const web = path.resolve(__dirname, '..');
const css = compileString('@use "fonts"; @use "generated/airport-tokens";', {
  loadPaths: [path.join(web, 'projects/maple-ui/src/lib')],
}).css;

const samples = [
  { text: 'Today', role: 'display-s', font: 'Lato-Light.woff2' },
  { text: 'Home', role: 'display-s', font: 'Lato-Light.woff2' },
  { text: 'Go to, or ask Maple', role: 'callout', font: 'Lato-Regular.woff2' },
  { text: 'Living room', role: 'body', font: 'Lato-Regular.woff2' },
  { text: 'View:', role: 'body', font: 'Lato-Bold.woff2', weight: 700 },
  { text: 'Settings', role: 'callout', font: 'Lato-Bold.woff2', weight: 700 },
  { text: 'NEEDS YOU', role: 'caps', font: 'Lato-Black.woff2' },
];

test('Airport type keeps reference advances when warm and row geometry through a font outage and reload', async ({
  page,
}) => {
  let available = false;
  const blocked = new Set<string>();
  await page.route('https://airport.test/**', async (route) => {
    const url = new URL(route.request().url());
    if (url.pathname.startsWith('/assets/fonts/')) {
      if (!available) {
        blocked.add(url.pathname);
        await route.abort('failed');
        return;
      }
      const file = path.join(
        web,
        'projects/maple-editor/src/assets/fonts',
        path.basename(url.pathname),
      );
      await route.fulfill({ body: readFileSync(file), contentType: 'font/woff2' });
      return;
    }
    const rows = samples
      .map(
        ({ text, role, weight }) =>
          `<div style="font:var(--airport-${role}-font);${weight ? 'font-weight:' + weight : ''}"><span>${text}</span></div>`,
      )
      .join('');
    await route.fulfill({
      contentType: 'text/html',
      body: `<style>${css} span{display:inline-block} </style>${rows}`,
    });
  });

  await page.goto('https://airport.test/');
  const rows = page.locator('body > div > span');
  expect(await rows.first().evaluate((el) => getComputedStyle(el).fontFamily)).toMatch(
    /^["']?Lato["']?,/,
  );
  const selectAirport = () =>
    page.evaluate(async () => {
      document.documentElement.style.setProperty(
        '--airport-sans-family',
        'var(--airport-reference-sans)',
      );
      document.body.getBoundingClientRect();
      return Promise.allSettled(
        [300, 400, 700, 900].map((weight) => document.fonts.load(weight + ' 16px "Airport Lato"')),
      ).then((states) =>
        states.every((state) => state.status === 'fulfilled' && state.value.length > 0),
      );
    });
  expect(await selectAirport()).toBe(false);
  expect(blocked.size).toBe(4);
  const geometry = () =>
    rows.evaluateAll((els) =>
      els.map((el) => {
        const box = el.getBoundingClientRect();
        return { width: box.width, height: box.height, top: box.top };
      }),
    );
  const cold = await geometry();
  available = true;
  await page.reload();
  expect(await selectAirport()).toBe(true);
  await page.evaluate(() => document.fonts.ready.then(() => true));
  const warm = await geometry();
  const referenceWidths = await rows.evaluateAll(async (els, samples) => {
    const widths: number[] = [];
    for (let i = 0; i < els.length; i++) {
      const el = els[i] as HTMLElement;
      const style = getComputedStyle(el);
      const family = 'Unscaled' + i;
      const face = await new FontFace(family, `url("/assets/fonts/${samples[i].font}")`, {
        weight: style.fontWeight,
      }).load();
      document.fonts.add(face);
      el.style.fontFamily = family;
      widths.push(el.getBoundingClientRect().width);
    }
    return widths;
  }, samples);
  for (let i = 0; i < samples.length; i++) {
    expect(warm[i].width, samples[i].text).toBeCloseTo(referenceWidths[i], 1);
    expect(cold[i].height, samples[i].text).toBe(warm[i].height);
    expect(cold[i].top, samples[i].text).toBe(warm[i].top);
    expect(Math.abs(cold[i].width - warm[i].width), samples[i].text).toBeLessThan(4);
  }
});
