const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_PATH || 'playwright');
const base = process.env.SITE_URL || 'http://127.0.0.1:8000';

(async () => {
  const browser = await chromium.launch({ chromiumSandbox:true, executablePath:process.env.CHROMIUM_PATH });
  try {
    const page = await browser.newPage();
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    const fits = async () => assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    for (const variant of ['studio','field']) {
      await page.setViewportSize({width:1360,height:900});
      await page.goto(`${base}/reference.html?variant=${variant}`);
      await page.waitForSelector('.model-ready',{timeout:60000});
      const buttons = page.locator('.finishes button');
      assert.equal(await buttons.count(),6);
      for (const button of await buttons.all()) {
        await button.click();
        assert.equal(await button.getAttribute('aria-pressed'),'true');
        assert.equal(await page.locator('html').getAttribute('data-finish'),await button.getAttribute('title'));
      }
      const name = variant==='studio'?'Marine':'Expedition';
      await page.locator(`.finishes [title=${name}]`).click();
      if (process.env.SCREENSHOT_DIR) await page.screenshot({path:`${process.env.SCREENSHOT_DIR}/${variant}-home.png`});
      await page.locator('.intro [data-bench=build]').click();
      await page.waitForSelector('#power-state[data-state=online]',{timeout:60000});
      assert.equal(await page.locator('html').getAttribute('data-variant'),variant);
      const pane = await page.locator('aside').boundingBox();
      assert.equal(pane.x === 0, variant === 'field', 'variant changes the actual configurator layout');
      assert.equal(await page.getAttribute(`[data-colour=${name}]`,'aria-pressed'),'true');
      if (process.env.SCREENSHOT_DIR) await page.screenshot({path:`${process.env.SCREENSHOT_DIR}/${variant}-bench.png`});
      await page.click('[data-stack=battery]');
      assert.equal(await page.locator('[data-layer=battery]').count(),2);
      await page.getByRole('button',{name:'Try the live interface ↗'}).click();
      await page.waitForSelector('#device-scroll #app');
      await page.click('#close-device');
      assert.equal(await page.locator('[data-layer=battery]').count(),2);
      await page.setViewportSize({width:375,height:812});
      await fits();
      console.log(`PASS: ${variant} finishes, module stack, live device and mobile width`);
    }
    await page.goto(`${base}/docs/`);
    await page.getByRole('heading',{name:'Documentation'}).waitFor();
    await fits();
    assert.deepEqual(errors,[]);
    console.log('PASS: docs shell');
  } finally { await browser.close(); }
})().catch(error => {console.error(error); process.exitCode=1;});
