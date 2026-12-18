// Renders the Airport "browsing folders" prototype into one PNG per screen and
// form factor, and writes the prototype's photo data as fixture.json, so the
// app captures and the design references come from the same source.
//
//   node design-export.cjs <built prototype dir> <out dir> [screen id]
//
// run.sh builds the prototype (its own build.py) into a scratch copy first.
const fs = require("fs");
const path = require("path");
const { chromium } = require("playwright");

const [protoDir, outDir, only] = process.argv.slice(2);
const screens = JSON.parse(
  fs.readFileSync(path.join(__dirname, "screens.json"), "utf8"),
).screens;
const sizes = JSON.parse(
  fs.readFileSync(path.join(__dirname, "screens.json"), "utf8"),
).sizes;
const url = "file://" + path.resolve(protoDir, "test.html");

async function exportFixture(browser) {
  const page = await browser.newPage();
  await page.goto(url);
  await page.waitForTimeout(400);
  const data = await page.evaluate(() => ({
    folders: FOLDERS,
    photos: PH.filter((p) => p.folder in FOLDERS).map((p) => ({
      ...p,
      img: p.img || p.id,
    })),
  }));
  fs.writeFileSync(
    path.join(outDir, "fixture.json"),
    JSON.stringify(data, null, 1),
  );
  await page.close();
}

async function step(page, action) {
  if (action.startsWith("key:")) return page.keyboard.press(action.slice(4));
  if (action.startsWith("js:")) return page.evaluate(action.slice(3));
  return page.click(action);
}

(async () => {
  fs.mkdirSync(outDir, { recursive: true });
  const browser = await chromium.launch();
  await exportFixture(browser);
  for (const [form, [w, h]] of Object.entries(sizes)) {
    for (const s of screens) {
      if (only && s.id !== only) continue;
      if (!s.forms.includes(form)) continue;
      const page = await browser.newPage({
        viewport: { width: w, height: h },
        deviceScaleFactor: 2,
      });
      const errors = [];
      page.on("pageerror", (e) => errors.push(e.message));
      await page.goto(url);
      await page.waitForTimeout(400);
      await page.evaluate("S.theme='dark';" + s.design[0]);
      await page.waitForTimeout(500);
      for (const a of s.design.slice(1)) {
        await step(page, a).catch((e) => errors.push(`${a}: ${e.message}`));
        await page.waitForTimeout(400);
      }
      // The prototype's own review bar (Sizes, View as) is not product UI.
      await page.addStyleTag({
        content: ".pmodel{visibility:hidden!important}",
      });
      await page.waitForTimeout(600);
      fs.mkdirSync(path.join(outDir, form), { recursive: true });
      await page.screenshot({ path: path.join(outDir, form, `${s.id}.png`) });
      if (errors.length) console.error(form, s.id, errors);
      await page.close();
    }
  }
  await browser.close();
})();
