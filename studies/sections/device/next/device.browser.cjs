// Run against a local static server. No mocked registry, flash or firmware.
const assert = require('node:assert/strict');
const {chromium} = require(process.env.PLAYWRIGHT_PATH || 'playwright');
const origin = process.env.SITE_URL || 'http://127.0.0.1:8000';
const preview = `${origin}/studies/sections/preview.html?section=device&v=d`;

async function exercise(browser, mobile) {
  const context = await browser.newContext({viewport:{width:mobile?320:1440,height:900},
    hasTouch:mobile, reducedMotion:mobile?'reduce':'no-preference'});
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.context().route('**/*', route => {
    const url = new URL(route.request().url());
    if (url.origin === origin) return route.continue();
    errors.push(`External request: ${url.origin}`);
    return route.abort();
  });
  await page.goto(preview + (mobile ? '&colour=Carbon&cells=0&usb=1' : ''));
  const device = page.frameLocator('iframe');
  assert.equal(await page.locator('.power').count(),0);
  const app = device.locator('html[data-storage=persistent] #app');
  const browse = app.getByRole('link',{name:'Collections',exact:true});
  const installed = app.getByRole('button',{name:/Options for Bicycle gears/});
  await app.getByRole('link',{name:'Sources',exact:true}).click();
  await app.locator('#sources .row').filter({hasText:'local.invalid'}).getByText('Signature verified').waitFor();
  assert.equal(await device.locator('.media-choice').count(),0);
  const background = locator => locator.evaluate(async e => {
    await Promise.all(e.getAnimations().map(a=>a.finished));
    return getComputedStyle(e).backgroundColor;
  });
  const toolbar = device.locator('.device-tools');
  const paper = await background(device.locator('#device-scroll'));
  assert.equal(await background(device.locator('.address')), paper);
  assert.equal(await toolbar.evaluate(e => getComputedStyle(e).colorScheme === 'dark'), mobile);
  assert.equal(await background(app.locator('header nav a[aria-current]').first()),
    await background(app.locator('.directory nav a[aria-current]').first()));
  await app.locator('#chat-toggle svg').waitFor();
  assert.doesNotMatch(await device.locator('.device-panel').innerText(),/Check Sources for verification|Search and maps use both volumes/);
  if (mobile) await browse.tap(); else await browse.press('Enter');
  const entry = app.locator('#collections .entry').filter({hasText:'Bicycle gears'});
  await entry.locator('.record').click();
  await app.getByRole('button',{name:'Download',exact:true}).click();
  await app.getByRole('button',{name:'Installed · 1'}).click();
  await installed.waitFor();
  // Native search otherwise downloads the embedding model on entry.
  await app.getByRole('link',{name:'Preferences',exact:true}).click();
  const offline = app.getByRole('switch',{name:'Offline only'});
  await offline.click();
  await app.locator('#preferences [aria-checked=true][aria-label="Offline only"]').waitFor();
  await app.locator('header a[href="/"]').last().click();
  await app.locator('#query').waitFor();
  if (!mobile) {
    const search = app.locator('.search-form button.primary');
    await app.locator('#query').fill('bicycle');
    await search.hover();
    await search.evaluate(e => Promise.all(e.getAnimations().map(a => a.finished)));
    const initialHover = await background(search);
    const initialField = await background(app.locator('.search-form'));
    const initialBar = await background(toolbar);
    const finish = name => device.locator(`[data-colour=${name}]`).evaluate(e => e.click());
    await finish('Carbon');
    await search.evaluate(e => Promise.all(e.getAnimations().map(a => a.finished)));
    assert.notEqual(await background(search), initialHover);
    assert.notEqual(await background(app.locator('.search-form')), initialField);
    assert.notEqual(await background(toolbar), initialBar);
    await finish('Original');
    assert.equal(await background(toolbar), initialBar);
  }
  await device.getByRole('button',{name:'Back',exact:true}).click();
  await offline.waitFor();
  await browse.click();await app.getByRole('button',{name:'Installed · 1'}).click();
  await installed.waitFor();
  // Assembly-driven power cycling is exercised on the composed homepage.
  assert.equal(await device.locator('#device-scroll').evaluate(e => e.scrollWidth <= e.clientWidth),true);
  await page.reload();
  await browse.click();await app.getByRole('button',{name:'Installed · 1'}).click();
  await installed.waitFor();
  if (!mobile) {
    // Same browser profile, not a second copy of the library. The waiting
    // worker must take ownership without polling, retry clicks or a reload.
    const standalone=await page.context().newPage();
    standalone.on('pageerror',error=>errors.push(error.message));
    await standalone.goto(`${origin}/build/device/#mode=device`);
    await standalone.getByText('Device in use',{exact:true}).waitFor();
    await page.goto('about:blank');
    await standalone.getByRole('button',{name:'Installed · 1'}).click();
    await standalone.getByRole('button',{name:/Options for Bicycle gears/}).waitFor();
    await standalone.getByRole('link',{name:'Storage',exact:true}).click();
    const reset=standalone.getByRole('button',{name:'Reset storage…'});
    standalone.once('dialog',dialog=>dialog.dismiss());await reset.click();
    await standalone.getByRole('link',{name:'Collections',exact:true}).click();
    await standalone.getByRole('button',{name:'Installed · 1'}).waitFor();
    await standalone.getByRole('link',{name:'Storage',exact:true}).click();
    standalone.once('dialog',dialog=>dialog.accept());await reset.click();
    await standalone.getByText('No collections installed on this storage.').waitFor();
    await standalone.close();
    await page.goto(preview);await browse.click();await app.getByRole('button',{name:'Installed · 0'}).waitFor();
  }
  assert.deepEqual(errors,[]);
  await context.close();
}
(async()=>{
  const browser=await chromium.launch({chromiumSandbox:true,executablePath:process.env.CHROMIUM_PATH});
  try {
    await exercise(browser,false);
    await exercise(browser,true);
    console.log('PASS desktop + touch: native settings, signed download, search navigation and persistent flash');
  } finally {await browser.close();}
})().catch(error=>{console.error(error);process.exitCode=1;});
