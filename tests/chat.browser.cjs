// Production UI, real Linux library, pinned GGUF and embedding collections.
const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_PATH || 'playwright');
const origin = new URL(process.env.LIBRARY_URL || 'http://127.0.0.1:4173').origin;

async function exercise(browser) {
  const context = await browser.newContext({ serviceWorkers: 'block', viewport: { width: 1360, height: 880 } });
  const external = [], calls = [], errors = [];
  await context.route('**/*', route => {
    const url = new URL(route.request().url());
    if (url.origin === origin) return route.continue();
    external.push(url.origin);
    return route.abort();
  });
  await context.addInitScript(() => {
    if (!localStorage.getItem('omnipotent:preferences')) localStorage.setItem('omnipotent:preferences', JSON.stringify({ offline: true }));
  });
  const page = await context.newPage();
  page.setDefaultTimeout(900_000);
  page.on('pageerror', error => { errors.push(error.message); console.error(error.message); });
  const transfers = [];
  let workers = 0;
  let discoveries = 0;
  page.on('worker', () => workers++);
  page.on('response', response => {
    if (response.url() === `${origin}/models`) discoveries++;
    if (response.url().startsWith(`${origin}/models/`)) {
      transfers.push({ url: response.url(), status: response.status(), range: response.request().headers().range });
    }
    if (response.url() === `${origin}/mcp`) {
      const data = response.request().postDataJSON();
      console.log('MCP', data.method, data.params?.name || '', response.status());
      if (data.method === 'tools/call') calls.push(data.params);
    }
  });
  await page.goto(`${origin}/settings#model`);
  async function choose(role,selector){
    await page.locator(`#model-${role}:enabled`).click({timeout:15000});
    const option=page.locator(`dialog input[type=radio]${selector}`).first();
    await option.check();
    const value=await option.inputValue();
    await page.getByRole('button',{name:'Use selected model'}).click();
    return value;
  }
  const searchKey=await choose('embedding',':not([value=""])');
  const gguf=await choose('chat','[value*="Q4_K_M.gguf/"]');
  assert.ok(searchKey && gguf);
  await page.reload();
  for(const [role,key] of [['embedding',searchKey],['chat',gguf]]){
    await page.locator(`#model-${role}:enabled`).click({timeout:15000});
    assert.equal(await page.locator('dialog input:checked').inputValue(),key);
    await page.keyboard.press('Escape');
  }
  assert.equal(transfers.length, 0, 'Choosing a model should not download weights');
  await page.goto(origin);
  assert.equal(await page.evaluate(() => crossOriginIsolated), true, 'The preview must enable isolated worker memory');
  const panel = page.getByRole('complementary', { name:'Chat', exact:true });
  const toggle = page.locator('#chat-toggle');
  const input = panel.getByLabel('Message');
  const overview = page.getByRole('region', {name:'AI Overview'});
  const query = 'Where is London?';
  await page.locator('#query').fill(query);
  await page.locator('#query').press('Enter');
  await page.locator('.result-title').first().waitFor();
  assert.equal(await overview.locator('.answer').count(), 0);
  console.log('Search results visible before generation.');
  await overview.locator('.answer, small:not([role])').first().waitFor();
  const answer = await overview.innerText();
  console.log('Overview:', answer);
  const metrics = await page.evaluate(() => performance.getEntriesByName('local-generation')[0]?.detail);
  assert.ok(metrics?.firstTokenMs > 0 && metrics.tokensPerSecond > 0, JSON.stringify(metrics));
  console.log('First overview:', metrics);
  assert.match(await overview.locator('.answer').innerText(), /England|United Kingdom|Great Britain/i);
  const cited = await overview.locator('.citation').evaluateAll(links => links.map(a => a.href));
  const listed = await overview.locator('ol a').evaluateAll(links => links.map(a => a.href));
  assert.ok(listed.length);
  if (cited.length) assert.deepEqual(new Set(listed), new Set(cited));
  const loaded = { files: transfers.length, workers, discoveries };
  assert.equal(transfers.length, 4);
  assert.equal(new Set(transfers.map(t => t.url)).size, 4);
  assert.equal(transfers.filter(t => t.url.startsWith(`${origin}/models/${searchKey}/`)).length, 3);
  assert.equal(transfers.filter(t => t.url.startsWith(`${origin}/models/${gguf.split('/').slice(0,2).join('/')}/`)).length, 1);
  assert.ok(transfers.every(t => t.status === 200 && !t.range));
  await overview.getByRole('button', {name:'Ask a follow-up'}).click();
  await panel.getByText(query, {exact:true}).waitFor();
  assert.equal(await panel.locator('.answer').first().innerText(), await overview.locator('.answer').innerText());
  const submit = async text => { await input.fill(text); await input.press('Enter'); };
  async function reply(count) {
    await page.waitForFunction(n => document.querySelector('#chat-panel [role="alert"]') ||
      (document.querySelectorAll('#chat-panel .answer').length >= n && document.querySelector('#chat-panel textarea:enabled')), count);
    assert.deepEqual(await panel.getByRole('alert').allTextContents(), []);
    const text = await panel.locator('.answer').last().innerText();
    console.log('Chat:', text);
    assert.ok(text.trim() && !text.includes('tool_call'));
    return text;
  }
  await submit('What river is that city on?');
  assert.match(await reply(2), /Thames/i);
  const resize = panel.getByRole('button', {name:'Resize chat sidebar'});
  const before = (await panel.boundingBox()).width;
  await resize.press('ArrowLeft');
  await page.waitForFunction(w => document.querySelector('#chat-panel').offsetWidth > w, before);
  await panel.getByRole('button', {name:'Close chat'}).click();
  await toggle.click();
  assert.match(await panel.innerText(), /Thames/i);
  await panel.locator('ol a').first().click();
  await page.locator('#article-title').waitFor();
  assert.ok(await panel.isVisible());
  await page.getByRole('button', {name:'Summarize', exact:true}).click();
  assert.ok((await reply(3)).length > 25);
  await panel.getByRole('button', {name:'New thread'}).click();
  assert.equal(await panel.locator('.answer').count(), 0);
  await submit('Where is London?');
  assert.match(await reply(1), /England|United Kingdom|Great Britain/i);
  assert.ok(calls.some(c => c.name === 'search_library' && c.arguments.embedding.length === 256));
  assert.ok(calls.every(c => ['search_library', 'read_article'].includes(c.name)));
  await submit('Explain that in more detail.');
  await panel.getByRole('button', {name:'Stop', exact:true}).click();
  const stopped = panel.getByRole('alert');
  await stopped.waitFor({ timeout: 5000 });
  assert.match(await stopped.innerText(), /^Stopped\./);
  assert.ok(await stopped.getByRole('button', { name: 'Retry' }).isVisible());
  await page.setViewportSize({width:390,height:844});
  await page.keyboard.press('Escape');
  await panel.waitFor({state:'hidden'});
  await toggle.click();
  await panel.waitFor();
  assert.equal(Math.round((await panel.boundingBox()).width), 390);
  assert.deepEqual({ files: transfers.length, workers, discoveries }, loaded);
  console.log('Cold start and conversation passed:', loaded);
  await page.goto(origin);
  await page.reload();
  await page.locator('#query').fill(query);
  await page.locator('#query').press('Enter');
  await overview.locator('.answer, small:not([role])').first().waitFor();
  assert.match(await overview.locator('.answer').innerText(), /England|United Kingdom|Great Britain/i);
  assert.equal(transfers.length, loaded.files);
  assert.equal(discoveries, loaded.discoveries);
  assert.deepEqual(external, []);
  assert.deepEqual(errors, []);
  console.log('Reload generated a new overview without model discovery, model downloads or external requests.');
}

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
  try { await exercise(browser); } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
