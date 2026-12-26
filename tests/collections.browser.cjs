// Run after building web/library. Exercise the real UI against controlled device responses.
const assert = require('node:assert/strict');
const path = require('node:path');
const { chromium } = require(process.env.PLAYWRIGHT_PATH || 'playwright');
const dist = path.resolve(__dirname, '../web/library/dist');

async function exercise(browser, width, reducedMotion) {
  const page = await browser.newPage({ viewport: { width, height: 850 }, reducedMotion, serviceWorkers: 'block' });
  page.setDefaultTimeout(6000);
  const errors = [];
  page.on('pageerror', e => errors.push(e.message));
  const release = { id: 'atlas', generation: 1, bytes: 1024, summary: { title: 'Island atlas', kind: 'map' } };
  const item = { publisher: 'publisher', release, compatible: true, required: 1024, blocked: false };
  const catalog = { capacity: 8192, free: 8192, sources: [{ url: 'https://example.org' }], installed: [], available: [item] };
  const calls = [];
  let finish = false;
  await page.route('**/*', async route => {
    const req = route.request();
    const key = new URL(req.url()).pathname;
    if (key === '/settings') return route.fulfill({ path: path.join(dist, 'index.html') });
    if (key === '/preview') return route.fulfill({ json: { management: true, registry_only: true } });
    if (key === '/status') return route.fulfill({ json: { wifi: { state: 'unsupported' }, battery: { state: 'unsupported' } } });
    if (key === '/library/usage') return route.fulfill({ json: { bundles: [], cache_bytes: 0, workspace_bytes: 0, decoder_bytes: 0 } });
    if (key === '/library') {
      if (req.method() === 'POST') {
        const cmd = req.postDataJSON();
        calls.push(cmd.action);
        if (cmd.action === 'download') {
          catalog.busy = 'Downloading';
          catalog.transfer = { job: calls.length, id: 'atlas', generation: 1, bytes: 512, total: 1024, phase: 'downloading' };
        } else if (cmd.action === 'pause') {
          assert.equal(cmd.job, catalog.transfer.job);
          catalog.busy = catalog.transfer = null;
          item.staged = 512;
        } else if (cmd.action === 'refresh') {
          await new Promise(resolve => setTimeout(resolve, 400));
        }
      } else if (finish && catalog.transfer) {
        catalog.busy = catalog.transfer = null;
        catalog.installed = [{ publisher: item.publisher, release, auto: false }];
      } else if (!calls.length) await new Promise(resolve => setTimeout(resolve, 300));
      return route.fulfill({ json: catalog });
    }
    if (key.startsWith('/model/')) return route.fulfill({ json: { configurable: false } });
    if (/^\/(assets|fonts)\/[\w.-]+$/.test(key)) return route.fulfill({ path: path.join(dist, key) });
    return route.fulfill({ status: 404 });
  });
  await page.addInitScript(() => {
    const animate = Element.prototype.animate;
    window.moves = [];
    Element.prototype.animate = function (...args) {
      if (this.hasAttribute('data-shift')) window.moves.push(this.dataset.shift);
      return animate.apply(this, args);
    };
  });
  await page.goto('http://localhost/settings#collections');
  const button = name => page.getByRole('button', { name, exact: true });
  await page.getByText('Opening library…').waitFor();
  await button('+ Browse').click();
  const atlas = page.locator('#collections .entry').filter({ hasText: 'Island atlas' });
  await atlas.waitFor();
  assert.match(await atlas.innerText(), /Map · Generation 1/);
  assert.equal(await page.evaluate(() => window.moves.includes('publisher:atlas')), reducedMotion !== 'reduce');
  await button('Download').click();
  assert.equal(await atlas.getByRole('progressbar', { name: 'Downloaded bytes for Island atlas' }).getAttribute('aria-valuenow'), '512');
  await button('Pause').click();
  await button('Close').click();
  await atlas.getByText(/Paused/).waitFor();
  await button('Resume').click();
  await atlas.getByRole('progressbar').waitFor();
  finish = true;
  await atlas.getByText(/Ready to use/).waitFor();
  await button('Options for Island atlas').click();
  await button('Remove download').waitFor();
  await atlas.getByLabel('Automatic updates for Island atlas').waitFor();
  await button('Refresh https://example.org').click();
  await page.getByText('Refreshing…').waitFor();
  await page.getByText('Signature verified').waitFor();
  assert.deepEqual(calls, ['download', 'pause', 'download', 'refresh']);
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  assert.deepEqual(errors, []);
  await page.close();
}

(async () => {
  const browser = await chromium.launch({ chromiumSandbox: true, executablePath: process.env.CHROMIUM_PATH });
  try {
    await exercise(browser, 1280, 'no-preference');
    await exercise(browser, 375, 'reduce');
  } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
