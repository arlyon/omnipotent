// Run against a local static server. No mocked registry, flash or firmware.
const assert = require('node:assert/strict');
const {chromium} = require(process.env.PLAYWRIGHT_PATH || 'playwright');
const origin = process.env.SITE_URL || 'http://127.0.0.1:8000';
const preview = `${origin}/studies/sections/preview.html?section=device&v=d`;

async function exercise(browser, mobile) {
  const page = await browser.newPage({viewport:{width:mobile?320:1440,height:900},
    hasTouch:mobile, reducedMotion:mobile?'reduce':'no-preference'});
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
  const power = page.locator('.power');
  const app = device.locator('html[data-storage=temporary] #app');
  const browse = app.locator('#collections .heading button');
  const installed = app.locator('#collections .entry').filter({hasText:'Bicycle gears'}).locator('button.plain[aria-expanded]');
  await app.locator('#sources .row').filter({hasText:'local.invalid'}).getByText('Signature verified').waitFor();
  assert.equal(await device.locator('.media-choice').count(),0);
  assert.doesNotMatch(await device.locator('.device-panel').innerText(),/Check Sources for verification|Search and maps use both volumes/);
  if (mobile) await browse.tap(); else await browse.press('Enter');
  const entry = app.locator('#collections .entry').filter({hasText:'Bicycle gears'});
  await entry.getByRole('button',{name:'Download'}).click();
  await installed.waitFor();
  // Native search otherwise downloads the embedding model on entry.
  const offline = app.getByRole('switch',{name:'Offline only'});
  await offline.click();
  await app.locator('#preferences [aria-checked=true][aria-label="Offline only"]').waitFor();
  await app.locator('header a[href="/"]').last().click();
  await app.locator('#query').waitFor();
  await device.getByRole('button',{name:'Back',exact:true}).click();
  await installed.waitFor();
  await power.click();
  await device.locator('.unreachable').waitFor();
  await page.locator('.power[aria-disabled=false]').click();
  await installed.waitFor();
  assert.equal(await device.locator('#device-scroll').evaluate(e => e.scrollWidth <= e.clientWidth),true);
  await page.reload();
  await browse.waitFor();
  assert.equal(await installed.count(),0);
  assert.deepEqual(errors,[]);
  await page.close();
}
(async()=>{
  const browser=await chromium.launch({chromiumSandbox:true,executablePath:process.env.CHROMIUM_PATH});
  try {
    await exercise(browser,false);
    await exercise(browser,true);
    console.log('PASS desktop + touch: native settings, signed download, search navigation, restart and fresh flash');
  } finally {await browser.close();}
})().catch(error=>{console.error(error);process.exitCode=1;});
