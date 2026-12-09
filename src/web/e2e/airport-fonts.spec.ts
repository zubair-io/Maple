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

test('Airport type keeps reference advances when warm and row geometry during a cold swap', async ({
  page,
}) => {
  let release!: () => void;
  const pending = new Promise<void>((resolve) => (release = resolve));
  await page.route('https://airport.test/**', async (route) => {
    const url = new URL(route.request().url());
    if (url.pathname.startsWith('/assets/fonts/')) {
      await pending;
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

  try {
    await page.goto('https://airport.test/', { waitUntil: 'domcontentloaded' });
    const rows = page.locator('body > div > span');
    expect(await rows.first().evaluate((el) => getComputedStyle(el).fontFamily)).toMatch(
      /^["']?Lato["']?,/,
    );
    await page.evaluate(() =>
      document.documentElement.style.setProperty(
        '--airport-sans-family',
        'var(--airport-reference-sans)',
      ),
    );
    expect(await rows.first().evaluate((el) => getComputedStyle(el).fontFamily)).toContain(
      'Airport Lato',
    );
    await page.evaluate(
      () =>
        new Promise<void>((done) =>
          requestAnimationFrame(() => requestAnimationFrame(() => done())),
        ),
    );
    const geometry = () =>
      rows.evaluateAll((els) =>
        els.map((el) => {
          const box = el.getBoundingClientRect();
          return { width: box.width, height: box.height, top: box.top };
        }),
      );
    const cold = await geometry();
    release();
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
  } finally {
    release();
  }
});
