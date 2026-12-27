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
  const MiB = 1024 ** 2;
  const installedRelease = { id: 'guide', generation: 2, bytes: 42 * MiB, summary: { title: 'Coastal guide', kind: 'article' } };
  const installed = { publisher: 'publisher', release: installedRelease, auto: false };
  const usage = {
    bundles: [{ id: installedRelease.id, generation: installedRelease.generation, bytes: installedRelease.bytes, articles: 12, rows: 24,
      sections: { records: 34 * MiB, routing: MiB, codebooks: MiB, codes: MiB, vectors: MiB, norms: MiB, mappings: MiB, directory: MiB, dictionary: MiB } }],
    cache_bytes: MiB, workspace_bytes: 2 * MiB, decoder_bytes: MiB,
  };
  const catalog = { capacity: 3 * 1024 ** 3, free: 3 * 1024 ** 3 - installedRelease.bytes, partial: 0,
    sources: [{ url: 'https://example.org' }], installed: [installed], available: [item] };
  const calls = [];
  let finish = false;
  await page.route('**/*', async route => {
    const req = route.request();
    const key = new URL(req.url()).pathname;
    if (key === '/settings') return route.fulfill({ path: path.join(dist, 'index.html') });
    if (key === '/preview') return route.fulfill({ json: { management: true, registry_only: true } });
    if (key === '/status') return route.fulfill({ json: { wifi: { state: 'unsupported' }, battery: { state: 'unsupported' } } });
    if (key === '/library/usage') return route.fulfill({ json: usage });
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
        catalog.installed = [installed, { publisher: item.publisher, release, auto: false }];
        catalog.free = catalog.capacity - installedRelease.bytes - release.bytes;
        delete item.staged;
      } else if (!calls.length) await new Promise(resolve => setTimeout(resolve, 300));
      return route.fulfill({ json: catalog });
    }
    if (key.startsWith('/model/')) return route.fulfill({ json: { configurable: false } });
    if (/^\/(assets|fonts)\/[\w.-]+$/.test(key)) return route.fulfill({ path: path.join(dist, key) });
    return route.fulfill({ status: 404 });
  });
  await page.goto('http://localhost/settings#collections');
  const button = name => page.getByRole('button', { name, exact: true });
  await page.getByText('Opening library…').waitFor();
  // Sample the real layout halfway through: all following content must move
  // by the same amount as the panel grows or shrinks, without detached titles.
  async function checkFold(control, below) {
    const sample = await control.evaluate(async (button, below) => {
      const panel = document.getElementById(button.getAttribute('aria-controls'));
      const positions = () => [panel.offsetHeight, ...below.map(selector =>
        document.querySelector(selector).getBoundingClientRect().top + scrollY)];
      const start = positions();
      button.click();
      await Promise.resolve();
      const animations = panel.getAnimations();
      for (const a of animations) { a.pause(); a.currentTime = a.effect.getTiming().duration / 2; }
      const mid = positions();
      for (const a of animations) a.finish();
      return { start, mid, end: positions(), count: animations.length };
    }, below);
    const { start, mid, end, count } = sample;
    assert.notEqual(start[0], end[0]);
    if (reducedMotion === 'reduce') assert.equal(count, 0);
    else assert.ok(mid[0] > Math.min(start[0], end[0]) && mid[0] < Math.max(start[0], end[0]), JSON.stringify(sample));
    for (const frame of [mid, end]) for (let i = 1; i < frame.length; i++) {
      assert.ok(Math.abs(frame[i] - start[i] - (frame[0] - start[0])) < 2, JSON.stringify(sample));
    }
  }
  const following = ['#sources .row', '#model h2'];
  await checkFold(button('+ Add source'), following);
  await checkFold(button('Cancel'), following);
  await checkFold(button('+ Browse'), ['#sources h2', ...following]);
  const atlas = page.locator('#collections .entry').filter({ hasText: 'Island atlas' });
  await atlas.waitFor();
  assert.match(await atlas.innerText(), /Map · Generation 1/);
  await checkFold(button('Close'), ['#sources h2', ...following]);
  await button('+ Browse').click();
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
  const storage = page.locator('#storage');
  const disclosure = name => storage.getByRole('button', { name });
  const toggle = async (control, key, expanded) => {
    await control.press(key);
    assert.equal(await control.getAttribute('aria-expanded'), String(expanded));
  };
  const breakdown = disclosure(/^Storage breakdown/);
  await breakdown.waitFor();
  assert.equal(await storage.locator('details, summary').count(), 0);
  assert.match(await storage.innerText(), /\b\d+(?:\.\d+)?\s*GiB\s+free\b/i);
  assert.doesNotMatch(await storage.innerText(), /\b3(?:\.0+)?\s*GiB\s+free\b/i);
  assert.equal(await storage.getByText(/Temporary files/).count(), 0);
  const vectorCodes = storage.getByText('Vector codes', { exact: true });
  await vectorCodes.waitFor({ state: 'hidden' });
  assert.equal(await breakdown.getAttribute('aria-expanded'), 'false');
  await checkFold(breakdown, ['#collections h2', '#collections h3', '#collections .row']);
  await toggle(breakdown, 'Space', false);
  const searchMemory = disclosure(/^Search memory/);
  await searchMemory.waitFor();
  assert.equal(await searchMemory.getAttribute('aria-expanded'), 'false');
  await toggle(searchMemory, 'Space', true);
  await toggle(searchMemory, 'Enter', false);
  await toggle(breakdown, 'Enter', true);
  assert.match(await storage.innerText(), /Island atlas/);
  const installedDetails = disclosure(/^Coastal guide/);
  await installedDetails.waitFor();
  assert.equal(await installedDetails.getAttribute('aria-expanded'), 'false');
  await toggle(installedDetails, 'Enter', true);
  assert.match(await storage.innerText(), /34 MiB/);
  assert.match(await storage.innerText(), /5 MiB/);
  await vectorCodes.waitFor({ state: 'hidden' });
  const technical = disclosure(/^Technical details/);
  await technical.waitFor();
  assert.equal(await technical.getAttribute('aria-expanded'), 'false');
  await toggle(technical, 'Space', true);
  await vectorCodes.waitFor({ state: 'visible' });
  assert.equal(await storage.locator('details, summary').count(), 0);
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  await toggle(technical, 'Enter', false);
  await vectorCodes.waitFor({ state: 'hidden' });
  await toggle(installedDetails, 'Space', false);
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
