const assert = require('node:assert/strict');
const {chromium} = require(process.env.PLAYWRIGHT_PATH || 'playwright');

(async () => {
  const browser = await chromium.launch({chromiumSandbox:true, executablePath:'/usr/bin/chromium-browser'});
  try {
    const page = await browser.newPage({hasTouch:true,reducedMotion:'reduce'});
    const errors = [];
    page.on('pageerror',err => errors.push(err.message));
    page.on('console',m => { if (m.type() === 'error') errors.push(m.text()); });
    page.setDefaultTimeout(6000);
    const button = name => page.getByRole('button',{name,exact:true});
    const input = page.getByRole('searchbox');
    const title = page.locator('article h3');
    const answer = page.locator('.answer');
    const matches = page.locator('.suggestions [role=status]');
    async function load(v,colour,width) {
      await page.context().setOffline(false);
      await page.setViewportSize({width,height:850});
      await page.goto(`${process.env.SITE_URL || 'http://127.0.0.1:8000'}/studies/sections/preview.html?section=search&v=${v}&colour=${colour}`);
      await page.locator('section[data-ready]').waitFor();
      await page.evaluate(() => document.fonts.ready);
      await page.context().setOffline(true);
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth),width);
    }
    async function drag(node,from,to) {
      const box = await node.boundingBox();
      const y = box.y+box.height*.45;
      await page.mouse.move(box.x+box.width*from,y);
      await page.mouse.down();
      await page.mouse.move(box.x+box.width*to,y,{steps:10});
      await page.mouse.up();
    }
    for (const v of 'def') {
      await load(v,'Carbon',320);
      await input.fill('  ');
      assert.equal(await matches.textContent(),'All 101 samples');
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth),320);
      await input.fill('<img src=x onerror=alert(1)>');
      assert.equal(await page.locator('img').count(),0);
      assert.equal(await matches.textContent(),'0 matches');
      assert.ok(await page.locator('.empty').isVisible());
      await button('Show all 101 samples').tap();
      assert.equal(await input.inputValue(),'');
      assert.equal(await title.textContent(),'Solar panel output');
      await input.fill('sOLar');
      assert.equal(await matches.textContent(),'5 matches');
      await input.press('ArrowDown');
      assert.equal(await title.textContent(),'Solar cells in series');
      await input.press('ArrowUp');
      assert.equal(await answer.textContent(),'80 Wh');
      await button('radio').tap();
      assert.equal(await answer.textContent(),'3.00 m');
      await button('Clear search').tap();
      assert.equal(await matches.textContent(),'All 101 samples');
      console.log(v, 'offline, touch, 320px, strange and empty queries, arrows');
    }
    await load('d','Marine',1440);
    await drag(page.getByRole('slider',{name:'Panel rating'}),.16,.99);
    assert.equal(await answer.textContent(),'400 Wh');
    await page.getByRole('slider',{name:'Peak sun'}).press('ArrowRight');
    assert.equal(await answer.textContent(),'450 Wh');
    await button('A solar compass Guide').press('Enter');
    await button('Next step').click();
    assert.match(await page.locator('article p').textContent(),/string/);
    await button('Next step').click();
    assert.ok(await button('Next step').isDisabled());
    await button('Solar panel output Calculator').click();
    assert.equal(await answer.textContent(),'450 Wh');
    await button('Clear search').click();
    await button('Next page').click();
    assert.equal(await title.textContent(),'Radio wavelength');
    await button('Previous page').click();
    assert.equal(await answer.textContent(),'450 Wh');
    console.log('D drag, keyboard, guide, preview memory and pagination');
    await load('e','Expedition',1280);
    const deck = page.getByRole('slider',{name:'Browse matching samples'});
    await drag(deck,.1,.93);
    assert.equal(await deck.getAttribute('aria-valuenow'),'9');
    await deck.press('Home');
    assert.equal(await answer.textContent(),'12.5 m/s');
    await deck.press('ArrowRight');
    assert.equal(await title.textContent(),'Waves in deep water');
    await button('+ wave').click();
    assert.equal(await matches.textContent(),'7 matches');
    await button('+ speed').click();
    assert.equal(await matches.textContent(),'1 match');
    assert.equal(await page.locator('.leaf.match').count(),1);
    await page.getByRole('slider',{name:'Period'}).press('End');
    assert.equal(await page.locator('figure text').textContent(),'225 m');
    await button('Undo last word').click();
    assert.equal(await input.inputValue(),'water wave');
    console.log('E fan drag and keyboard, real narrowing, undo and wavelength');
    await load('f','Alpine',1150);
    assert.equal(await matches.textContent(),'1 match');
    await page.getByRole('slider',{name:'Time elapsed'}).press('Home');
    assert.equal(await answer.textContent(),'0.00 Mercury orbits');
    await button('Clock Solar time').press('Enter');
    assert.equal(await answer.textContent(),'15:00');
    await page.getByRole('slider',{name:'Longitude'}).press('ArrowLeft');
    assert.equal(await answer.textContent(),'14:56');
    await button('Back to search results').click();
    assert.equal(await title.textContent(),'The inner solar system');
    assert.equal(await answer.textContent(),'0.00 Mercury orbits');
    await page.emulateMedia({reducedMotion:'no-preference'});
    await load('f','Camo',390);
    await button('Calculator Solar panel output').tap();
    assert.equal(await answer.textContent(),'80 Wh');
    assert.deepEqual(errors,[]);
    console.log('F spatial selection and return, memory, clock and touch; no page or console errors');
  } finally {
    await browser.close();
  }
})();
