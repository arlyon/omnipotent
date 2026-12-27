const assert = require('node:assert/strict');
const {chromium} = require(process.env.PLAYWRIGHT_PATH || 'playwright');
const base = process.env.SITE_URL || 'http://127.0.0.1:8000';

(async () => {
  const browser = await chromium.launch({chromiumSandbox:true, executablePath:process.env.CHROMIUM_PATH});
  try {
    const page = await browser.newPage({reducedMotion:'reduce', viewport:{width:320,height:700}});
    const errors = [];
    page.on('pageerror', e => errors.push(e.message));
    page.on('console', m => { if (m.type() === 'error') errors.push(m.text()); });
    const locator = selector => page.locator(selector);
    const button = name => page.getByRole('button',{name,exact:true});
    const load = async v => {
      await page.goto(`${base}/studies/sections/preview.html?section=search&v=${v}&colour=Carbon`);
      await locator('section[data-ready]').waitFor();
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth),320);
    };
    await load('a');
    const input = page.getByRole('searchbox');
    await input.press('ArrowDown');
    assert.equal(await locator('.paging span').textContent(),'02 / 04');
    await button('Previous note').click();
    assert.equal(await locator('h3').textContent(),'Radio wavelengths');
    await input.fill('<img src=x>');
    assert.ok(await locator('.no-results').isVisible());
    assert.equal(await locator('img').count(),0);
    await input.fill('SOLAR');
    assert.equal(await locator('h3').textContent(),'Solar cells in series');
    assert.ok(await button('Next note').isDisabled());
    await button('Clear search').click();
    assert.equal(await locator('.results button').count(),24);
    await button('maps').click();
    assert.equal(await locator('h3').textContent(),'Reading contour lines');

    await load('b');
    await button('satellite').click();
    assert.equal(await locator('.decision').textContent(),'No matching key');
    await button('radio').click();
    assert.equal(await locator('.decision').textContent(),'Found in 4 notes');
    await button('Previous comparison').click();
    assert.equal(await locator('.walk .pending').count(),1);
    await button('Next comparison').click();
    await button('Replay').click();
    await button('Pause').click();
    assert.ok(await button('Play').isVisible());
    await page.emulateMedia({reducedMotion:'no-preference'});
    await button('water').click();
    await button('Replay').waitFor();
    assert.equal(await locator('.decision').textContent(),'Found in 5 notes');

    await load('c');
    await button('solar').click();
    await button('the').click();
    await button('Run again').click();
    await locator('.elapsed').filter({hasText:/ms|resolution/}).waitFor();
    assert.equal(await locator('.hits').textContent(),'24');
    assert.equal(await locator('.comparisons').textContent(),String(await locator('.arcs g').count()));
    await locator('summary').press('Enter');
    assert.equal((await locator('.durations').textContent()).split(' · ').length,9);
    await page.evaluate(() => { performance.now = () => 0; });
    await button('Run again').click();
    await page.getByText('Below timer resolution').waitFor();
    assert.deepEqual(errors,[]);
    console.log('Search: results, comparison playback, timing, reduced motion and mobile fit passed.');
  } finally {
    await browser.close();
  }
})();
