const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_PATH || 'playwright');
const base = process.env.SITE_URL || 'http://127.0.0.1:8000';

// Live smoke test: deliberately exercise the published registry, not the device demo.
(async () => {
  const browser = await chromium.launch({chromiumSandbox: true, executablePath: process.env.CHROMIUM_PATH});
  try {
    const page = await browser.newPage({viewport: {width: 1280, height: 800}, hasTouch: true});
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.goto(base);
    const link = page.locator('.product-nav').getByRole('link', {name: 'Index'});
    await link.waitFor();
    for (const width of [1280, 851, 671, 421, 390, 320]) {
      await page.setViewportSize({width, height: 800});
      assert.ok(await link.evaluate(el => {
        const nav = el.closest('header');
        return nav.scrollWidth <= innerWidth && el.getBoundingClientRect().left >= nav.querySelector('.brand').getBoundingClientRect().right;
      }), `Navigation at ${width}px`);
    }
    await page.route('**/index.json', route => route.abort(), {times: 1});
    await link.tap();
    await page.locator('#retry').tap();
    const rows = page.locator('#results button:visible');
    await rows.first().waitFor({timeout: 65000});
    const count = await rows.count();
    assert.match(await page.getByRole('status').innerText(), new RegExp(`^${count} collections? · `));
    const first = await rows.first().locator('strong').innerText();
    await rows.first().tap();
    assert.equal(await page.locator('dialog h2').innerText(), first);
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth && document.querySelector('dialog').scrollWidth <= innerWidth));
    await page.locator('#close').tap();
    await page.setViewportSize({width: 1280, height: 800});
    const search = page.getByRole('searchbox');
    await search.fill('no-such-collection-123456789');
    assert.equal(await rows.count(), 0);
    assert.equal(await page.locator('aside').isVisible(), false);
    await search.fill(first);
    assert.ok(await rows.count() > 0);
    await search.clear();
    const kind = await page.locator('select option').nth(1).getAttribute('value');
    await page.locator('select').selectOption(kind);
    assert.ok(await rows.count() > 0);
    assert.ok((await rows.locator('span:first-of-type').allInnerTexts()).every(value => value === kind));
    await page.locator('select').selectOption('');
    await rows.last().press('Enter');
    assert.equal(await page.locator('aside h2').innerText(), await rows.last().locator('strong').innerText());
    assert.deepEqual(errors, []);
    console.log(`PASS: navigation, retry, touch, search, type filter and keyboard inspection (${count} collections)`);
  } finally {
    await browser.close();
  }
})();
