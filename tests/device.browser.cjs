const assert = require('node:assert/strict');
const { generateKeyPairSync } = require('node:crypto');
const { execFileSync } = require('node:child_process');
const { mkdtempSync, writeFileSync, readFileSync, rmSync } = require('node:fs');
const { tmpdir } = require('node:os');
const { join, resolve } = require('node:path');
const { chromium } = require(process.env.PLAYWRIGHT_PATH || 'playwright');
const base = process.env.SITE_URL || 'http://127.0.0.1:8000';

// Stage a signed OMNIBIN with the real packer. Only the disposable signing key
// and tiny native tile archive are fixtures; no browser route is mocked.
function registry(dir) {
  const tile=require('node:zlib').gzipSync('test vector tile');
  const map=Buffer.alloc(134+tile.length);
  map.write('PMTiles\x03');
  [127,5,132,2,134,0,134,tile.length].forEach((n,i)=>map.writeBigUInt64LE(BigInt(n),8+i*8));
  map.set([1,2,1,0,1],97);map.set([1,0,1,tile.length,1],127);map.write('{}',132);
  map.set(tile,134);
  writeFileSync(join(dir,'map.pmtiles'),map);
  const {privateKey}=generateKeyPairSync('ed25519');
  writeFileSync(join(dir,'key.der'),privateKey.export({format:'der',type:'pkcs8'}),{mode:0o600});
  execFileSync(resolve(process.env.PACK || 'target/debug/omnipotent-pack'),['registry','stage','--root','public','--key','key.der','--input','map.pmtiles','--id','city'],{cwd:dir});
  const index=join(dir,'public/index.json');
  const {sha256}=JSON.parse(readFileSync(index,'utf8')).index.collections[0];
  return [index,join(dir,'public/objects/sha256',sha256.slice(0,2),sha256)];
}
(async()=>{
  const dir=mkdtempSync(join(tmpdir(),'omnipotent-browser-'));
  const browser=await chromium.launch({chromiumSandbox:true,executablePath:process.env.CHROMIUM_PATH});
  try {
    const files=registry(dir);
    const page=await browser.newPage({reducedMotion:'reduce'});
    const errors=[];
    page.on('pageerror',error=>errors.push(error.message));
    page.on('request',request=>{
      const url=new URL(request.url());
      if(/^https?:/.test(url.protocol) && (url.origin!==new URL(base).origin || /^\/(library|preview|maps|tiles|status|bootstrap|resources|models?|mcp|search)\b/.test(url.pathname))) errors.push(url.href);
    });
    page.setDefaultTimeout(12000);
    const mode=async name=>{
      if(name==='device')return page.click('#try-device');
      if(await page.isVisible('#close-device')){
        await page.click('#close-device');
        await page.locator('.drawer').waitFor({state:'detached'});
      }
      if(name==='build'){
        if(await page.isVisible('.back'))await page.click('.back');
      }else await page.click(name==='inspect'?'#inspect-hardware':'#edit-display');
    };
    const status=name=>page.waitForSelector(`#power-state[data-state=${name}]`);
    // Reload recreates the WebGL scene and WASM worker, just like first load.
    const boot=()=>page.waitForSelector('#power-state[data-state=online]',{timeout:45000});
    const part=async id=>{await page.click(`[data-id=${id}]`);await page.click('#toggle');};
    await page.goto(`${base}/build/device/#mode=device`);
    await boot();
    const section=name=>page.getByRole('link',{name,exact:true}).click();
    const showInstalled=()=>page.getByRole('button',{name:/^Installed ·/}).click();
    await section('Sources');
    const central=page.getByRole('button',{name:'Omnipotent Central',exact:true});
    await central.waitFor();
    await page.getByText('✓ Built-in · Verified publisher',{exact:true}).waitFor();
    const sharing=checked=>page.getByRole('switch',{name:'Share collections',checked});
    await sharing(true).click();await sharing(false).waitFor();
    await page.reload();await boot();await section('Sources');
    await sharing(false).click();await sharing(true).waitFor();
    const ink=text=>page.waitForFunction(text=>document.querySelector('#framebuffer canvas').ariaLabel.includes(text),text);
    await ink('BATTERY / 1 CLIENT');
    assert.equal(await page.locator('.drawer .media-choice').count(),0);
    const volume=page.getByRole('combobox',{name:'Download to',exact:true});
    async function useVolume(index){
      await mode('inspect');await page.click('[data-id=sdCard]');
      await volume.selectOption({index});await mode('device');
    }
    await useVolume(1);
    // The UI rounds free space after subtracting two 16 KiB metadata banks.
    const emptyCard=async mib=>{await section('Storage');return page.waitForFunction(expected=>{
      const match=document.querySelector('#storage')?.innerText.match(/([\d.]+) MiB free/);
      return match && Math.abs(Number(match[1])-expected)<0.05;
    },mib-32/1024);};
    await emptyCard(512);
    await page.locator('.device-tools input').setInputFiles(files);
    await section('Sources');
    await page.locator('#sources [data-row^="https://local.invalid"]').waitFor();
    await section('Collections');
    await page.locator('#collections [data-row$=":city"] .record').click();
    await page.getByRole('button',{name:'Download',exact:true}).click();
    await showInstalled();
    await page.getByRole('button',{name:/Options for city/i}).waitFor();
    await ink('1 COLLECTION ');
    await mode('inspect');await part('cap');await part('sled');await part('sdLid');await part('sdCard');
    await page.click('[data-id=sdCard]');
    assert.ok(await volume.locator('option').nth(1).isDisabled());
    await mode('device');await section('Sources');await central.waitFor();
    await page.locator('#app header a[href="/map"]').click();
    await page.getByText('No map collections installed.').waitFor();
    const nav=page.locator('.device-tools');
    await nav.getByLabel('Back',{exact:true}).click();await central.waitFor();
    await nav.getByLabel('Forward',{exact:true}).click();
    assert.match(await nav.innerText(),/\/map/);
    await nav.getByLabel('Back',{exact:true}).click();await central.waitFor();
    assert.equal(new URL(page.url()).pathname,'/build/device/');
    await mode('inspect');await page.click('[data-id=sdCard]');
    await page.fill('#card-size','128');await page.click('#new-card');await page.click('#toggle');
    await useVolume(1);
    await emptyCard(128);
    assert.equal(await page.getByRole('button',{name:/Options for city/i}).count(),0);
    await mode('inspect');await part('sdCard');await page.click('[data-id=sdCard]');
    await page.selectOption('#card-picker',{index:0});await page.click('#toggle');await page.click('#restore');
    await useVolume(1);await section('Collections');await showInstalled();
    await page.getByRole('button',{name:/Options for city/i}).waitFor();
    await useVolume(0);await section('Storage');await page.locator('#storage').getByText(/3 GiB free/).waitFor();
    await section('Collections');
    await page.getByRole('button',{name:'Browse',exact:true}).click();
    // The catalogue is virtualised: find releases by ID, not initial viewport position.
    const catalogueSearch=page.getByLabel('Search collections',{exact:true});
    await catalogueSearch.fill('wikipedia');
    await page.locator('#collections').getByText(/Wikipedia/i).first().waitFor();
    for(const id of ['uk-map','edinburgh-map','edinburgh-terrain','embeddinggemma-2','lfm-chat']) {
      await catalogueSearch.fill(id);
      await page.locator(`#collections [data-row$=":${id}"] .record`).click();
      assert.ok(await page.getByRole('button',{name:'Download',exact:true}).isEnabled());
      await page.getByRole('dialog').getByRole('button',{name:'Close',exact:true}).click();
    }
    await page.reload();await boot();await section('Sources');await central.waitFor();
    await page.locator('#sources button[aria-label^="Options for"]').click();
    await page.getByRole('button',{name:'Disable source',exact:true}).click();
    await central.waitFor({state:'detached'});
    await page.reload();await boot();await section('Sources');await page.getByText(/No sources yet/).waitFor();
    await page.locator('.device-tools input').setInputFiles(files);
    await page.getByText('Signature verified').waitFor();
    await section('Collections');
    await page.locator('#collections [data-row$=":city"] .record').click();
    await page.getByRole('button',{name:'Download',exact:true}).click();
    const installed=async()=>{await section('Collections');await showInstalled();await page.getByRole('button',{name:/Options for city/i}).waitFor();};
    await installed();
    const original=page.workers().find(worker=>worker.url().endsWith('/device.worker.mjs'));
    assert.ok(original);
    await mode('inspect');await part('cap');await status('online');await part('sled');await status('online');
    await mode('scenarios');assert.ok(await page.isDisabled('#play'));
    await mode('device');await installed();
    assert.ok(page.workers().includes(original),'Extraction must not reboot the computer');
    await mode('inspect');await part('cover');
    for(const id of ['cell1','cell2','cell3']) await part(id);
    await status('offline');
    await mode('build');await page.click('[data-stack=battery]');await status('online');
    await page.locator('[data-layer=battery]').last().click();await status('offline');
    await page.click('[data-stack=usb]');await status('online');
    await page.click('[data-layer=usb]');await status('offline');
    await mode('inspect');await part('cell3');await status('online');
    await part('cell2');await part('cell1');await part('cover');
    await part('board');await status('offline');
    await mode('device');assert.equal(await page.locator('#app').count(),0);
    await page.getByText('ERR_DEVICE_UNPOWERED').waitFor();
    await page.getByRole('button',{name:'Retry'}).click();
    await page.getByText(/Still offline/).waitFor();
    await page.setViewportSize({width:375,height:812});
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
    await page.setViewportSize({width:1280,height:720});
    await mode('build');await page.click('[data-stack=usb]');await status('online');
    await mode('device');await installed();
    await mode('build');await page.click('[data-layer=usb]');await status('offline');
    await mode('inspect');await part('board');await status('online');
    await mode('scenarios');assert.ok(await page.isDisabled('#play'));
    await mode('inspect');await page.click('#restore');await status('online');
    await mode('scenarios');assert.ok(await page.isEnabled('#play'));
    await mode('device');await installed();
    await page.reload();await boot();await installed();
    await mode('build');await page.click('[data-layer=battery]');await status('offline');
    await page.click('[data-stack=usb]');await status('online');await ink('USB / NO CLIENTS');
    await page.click('[data-layer=head]');await status('offline');
    // Read through the actual transport after the UI releases its flash handle.
    const {tile,usage,search}=await page.evaluate(async()=>{
      const {startDevice}=await import('/web/workbench/device.mjs');
      let host;
      await new Promise((resolve,reject)=>{
        host=startDevice((state,error)=>state==='online'?resolve():reject(new Error(error)));
      });
      try {
        // Exercise a real streamed membership request larger than both the
        // header workspace and the old worker transfer buffer.
        const member={publisher:'a'.repeat(64),id:'absent-map'};
        const selection=JSON.stringify(Array(3200).fill(member));
        if(selection.length<=256*1024) throw Error('Selection fixture too small');
        const plan=await host.request('/library/plan',{method:'POST',body:selection});
        if(!plan.ok || (await plan.json()).missing.length!==1) throw Error('Large selection not resolved');
        const usage=await (await host.request('/library/usage')).json();
        const body=JSON.stringify({embedding:Array(256).fill(-127)});
        const search=await host.request('/search',{method:'POST',body});
        const tile=await (await host.request('/tiles/city/1/0/0/0')).text();
        return {tile,usage,search:search.status};
      } finally {host.stop();}
    });
    assert.equal(tile,'test vector tile');
    assert.equal(search,200);
    assert.equal(usage.decoder_bytes,2*1024*1024);
    assert.equal(usage.cache_bytes,512*1024);
    assert.deepEqual(errors,[]);
    console.log('PASS: local Rust API, signed install, power loss, flash reboot, reload and USB supply');
  } finally {await browser.close();rmSync(dir,{recursive:true,force:true});}
})().catch(error=>{console.error(error);process.exitCode=1;});
