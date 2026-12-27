// Run against the mounted static export after `npm run build` in web/docs.
const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_PATH || 'playwright');
const origin = process.env.SITE_URL || 'http://127.0.0.1:8000';

(async () => {
  const browser = await chromium.launch({ chromiumSandbox: true, executablePath: process.env.CHROMIUM_PATH });
  try {
    const page = await browser.newPage();
    const errors = [];
    page.setDefaultTimeout(10000);
    page.setDefaultNavigationTimeout(45000);
    page.on('pageerror', (error) => errors.push(error.message));
    page.on('response', (response) => {
      if (response.status() >= 400) errors.push(response.url());
    });
    const { chapters } = await import('../web/docs/app/chapters.mjs');
    const links = new Set();
    const targets = new Set();
    for (const id of ['', ...chapters]) {
      const url = `${origin}/docs/${id && id + '/'}`;
      const response = await page.goto(url);
      assert.ok(response.ok(), url);
      await page.locator('main h1').waitFor();
      await page.evaluate(() => document.fonts.ready);
      if (id) assert.equal(await page.locator('article').getAttribute('id'), `chapter-${id}`);
      // Source paths and build commands are not simulator instructions.
      const prose = (await page.locator('main').innerText()).replaceAll(
        /web\/workbench\/|build:workbench/g,
        '',
      );
      assert.doesNotMatch(prose, /simulat(ed|or)|Workbench|Fumadocs|public landing page/i);
      targets.add(url);
      for (const anchor of await page.locator('main [id]').evaluateAll((nodes) => nodes.map((n) => n.id)))
        targets.add(`${url}#${anchor}`);
      for (const link of await page
        .locator('main a, .rail a')
        .evaluateAll((nodes) => nodes.map((n) => n.href))) {
        if (link.startsWith(`${origin}/docs/`) && !link.startsWith(`${origin}/docs/boards/`)) links.add(link);
      }
      for (const width of [1440, 390, 320]) {
        await page.setViewportSize({ width, height: 860 });
        assert.equal(
          await page.evaluate(() => document.documentElement.scrollWidth),
          width,
          `${id} at ${width}`,
        );
      }
    }
    for (const link of links) assert.ok(targets.has(link), link);
    await page.getByRole('button', { name: 'Show chapters' }).click();
    await page.getByRole('link', { name: 'Bill of materials' }).click();
    await page.waitForURL('**/docs/bom/**');
    const button = (name) => page.getByRole('button', { name, exact: true });
    const rows = page.locator('.bom-list tbody tr');
    const filter = page.getByRole('searchbox', { name: 'Filter parts' });
    for (const [name, count] of [
      ['Mainboard A2', 34],
      ['Radio A2', 5],
      ['Display A1', 22],
      ['USB-C base A0', 26],
    ]) {
      await button(name).click();
      assert.equal(await rows.count(), count);
      for (const file of await page
        .locator('.board-files a')
        .evaluateAll((nodes) => nodes.map((n) => n.href))) {
        const res = await page.request.get(file);
        assert.ok(res.ok() && (await res.body()).length > 100, file);
      }
    }
    await filter.fill('Mill-Max');
    assert.equal(await rows.count(), 1);
    assert.match(await rows.innerText(), /J2.*4$/);
    await button('Display A1').click();
    await page.getByLabel('Component filter').selectOption('dnp');
    assert.equal(await rows.count(), 2);
    await button('Mainboard A2').click();
    await button('J1').click();
    assert.equal(await button('Back').getAttribute('aria-pressed'), 'true');
    await filter.fill('TPS63802DLAR');
    assert.equal(await rows.count(), 2);
    await button('U3').click();
    assert.match(await page.locator('.part-details').innerText(), /Texas Instruments/);
    assert.equal(await button('Front').getAttribute('aria-pressed'), 'true');
    await page.locator('.pcb img').evaluate((img) => img.decode());
    const csv = await (await page.request.get(`${origin}/docs/boards/octopart.csv`)).text();
    assert.match(csv, /TPS63802DLAR,2,"U2, U3"/);
    assert.match(csv, /0906-0-15-20-76-14-11-0,4,J2/);
    assert.doesNotMatch(csv, /Display A1|TPS259470LRPW/);
    await page.keyboard.press('Control+k');
    await page.getByRole('searchbox', { name: 'Search the manual' }).fill('BM25');
    await page.keyboard.press('Enter');
    await page.waitForURL('**/docs/bm25/**');
    await page.goto(`${origin}/docs/architecture/`);
    const map = page.locator('.runtime-map');
    assert.equal(await map.locator('a').count(), 5);
    assert.equal(await map.getByText('Search application').locator('..').getAttribute('href'), '/docs/web/');
    assert.equal(await map.getByText('WASM web build').locator('..').getAttribute('href'), '/docs/browser/');
    await page.goto(`${origin}/docs/entrypoints/`);
    const modules = page.locator('.entry-map section');
    assert.match(await modules.innerText(), /Query inference/);
    assert.doesNotMatch(await modules.innerText(), /device\.wasm/);
    for (const [entry, role] of [
      ['WASM web build', 'Device worker'],
      ['ESP32-S31 firmware', 'NOR storage'],
      ['ESP32-C6 firmware', 'HTTP file serving'],
      ['Linux host', 'Filesystem storage'],
      ['Collection packer', 'Passage inference'],
      ['Search application', 'Device API client'],
    ]) {
      await button(entry).click();
      assert.ok((await modules.innerText()).includes(role), entry);
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), 320);
      for (const href of await modules.locator('a').evaluateAll((ns) => ns.map((n) => n.href))) {
        if (href.startsWith(origin)) assert.ok(targets.has(href), href);
      }
    }
    await page.goto(`${origin}/docs/graph/`);
    const graph = require('../web/docs/app/packages.json');
    assert.ok(!graph.nodes.some((n) => ['site', 'docs'].includes(n.key)));
    const nodes = page.locator('.dag [data-node]');
    assert.equal(await nodes.count(), graph.nodes.length);
    assert.equal(await page.locator('.dag .edge').count(), graph.edges.length);
    const inspect = page.getByLabel('Inspect component');
    await inspect.selectOption('core');
    const info = page.locator('.dag-info [aria-live]');
    assert.match(await info.innerText(), /nanofish · Cargo/);
    assert.match(await info.innerText(), /Linux · Test/);
    assert.match(await info.innerText(), /ESP32-S31 · Test/);
    await page.getByLabel('Tests & examples').uncheck();
    await inspect.selectOption('core');
    assert.doesNotMatch(await info.innerText(), /Test/);
    const target = page.getByLabel('Target', { exact: true });
    await target.selectOption('esp32s31');
    await page.getByLabel('Optional', { exact: true }).uncheck();
    assert.deepEqual((await nodes.evaluateAll((ns) => ns.map((n) => n.dataset.node))).sort(), [
      'core',
      'display',
      'esp32s31',
      'nanofish',
    ]);
    await target.selectOption('esp32c6');
    assert.equal(await nodes.count(), 3);
    await button('Fit').click();
    assert.ok(await page.locator('.dag-view').evaluate((el) => el.scrollWidth <= el.clientWidth + 1));
    await button('Zoom in').click();
    await target.selectOption('browser');
    assert.equal(await page.locator('[data-node=web]').count(), 0);
    await target.selectOption('web');
    assert.equal(await page.locator('[data-node=browser]').count(), 0);
    await button('Q4 kernel').click();
    assert.match(await info.innerText(), /SIMD/);
    await page.goto(`${origin}/docs/packages/`);
    assert.equal(await page.locator('.packages section').count(), graph.nodes.length);
    await page.getByRole('searchbox', { name: 'Filter components' }).fill('omnipotent-core');
    assert.equal(await page.locator('.packages section').count(), 1);
    assert.match(
      await page.locator('.packages section a').first().getAttribute('href'),
      /omnipotent-core\/Cargo.toml$/,
    );
    assert.deepEqual(errors, []);
    console.log(
      `${chapters.length} chapters, ${links.size} links, 3 widths, search, 4 boards, sourcing CSV, ${graph.nodes.length} components and ${graph.edges.length} links passed`,
    );
  } finally {
    await browser.close();
  }
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
