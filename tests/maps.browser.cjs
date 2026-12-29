// Production library UI with local synthetic tile responses; no registry or external data.
// Run in a hard-capped, swap-free scope (see docs/atlas-viewer.md).
const assert = require('node:assert/strict');
const path = require('node:path');
const { chromium } = require(process.env.PLAYWRIGHT_PATH || 'playwright');
const dist = process.env.MAP_DIST || path.resolve(__dirname,'../web/library/dist');
const archive = (id,bounds,max_zoom=6,terrarium=false) => ({id,title:id,licenses:[{identifier:terrarium?'Elevation data':'ODbL-1.0',attribution:terrarium?'Local elevation producers':'© OpenStreetMap contributors',url:'https://example.org/terms'}],bounds,max_zoom,min_zoom:0,generation:1,terrarium});

// A valid tiny MVT landcover polygon, made locally rather than fetched from a map provider.
function varint(value) { const out=[]; do { let byte=value%128;value=Math.floor(value/128);out.push(byte+(value?128:0)); } while(value);return Buffer.from(out); }
function field(id,value) { const data=Buffer.isBuffer(value)?value:varint(value);return Buffer.concat([varint(id*8+(Buffer.isBuffer(value)?2:0)),...(Buffer.isBuffer(value)?[varint(data.length)]:[]),data]); }
const geometry=Buffer.concat([9,0,0,26,8192,0,0,8192,8191,0,15].map(varint));
const feature=Buffer.concat([field(1,1),field(3,3),field(4,geometry)]);
const layer=Buffer.concat([field(15,2),field(1,Buffer.from('landcover')),field(2,feature),field(5,4096)]);
const vector=field(3,layer);

async function exercise(browser,width,terrainOnly=false) {
  const context=await browser.newContext({viewport:{width,height:850},hasTouch:width<600,reducedMotion:'reduce',serviceWorkers:'block'});
  const page=await context.newPage();page.setDefaultTimeout(20000);
  const errors=[],requests=[]; let tileBytes=0; const started=Date.now();
  page.on('pageerror',e=>errors.push(e.message));
  const dem=await page.evaluate(()=>{const canvas=document.createElement('canvas');canvas.width=canvas.height=512;const ctx=canvas.getContext('2d');const pixels=ctx.createImageData(512,512);for(let y=0;y<512;y++)for(let x=0;x<512;x++){const at=(y*512+x)*4;pixels.data[at]=128;pixels.data[at+1]=8+Math.floor(x/32);pixels.data[at+3]=255;}ctx.putImageData(pixels,0,0);return canvas.toDataURL('image/png').split(',')[1];});
  const leaves=[archive('a-west-sparse',[-4,49,0,54]),archive('west',[-4,49,0,54]),archive('east',[0,49,4,54],8),archive('alaska',[170,45,-130,72]),
    archive('dem',[-8,48,8,56],4,true),...Array.from({length:1000},(_,i)=>archive(`island-${i}`,[i/100,10,(i+1)/100,11]))];
  const installed=terrainOnly?leaves.filter(a=>a.terrarium):leaves;
  let corrupt=false;
  await page.route('**/*',async route=>{
    const url=new URL(route.request().url()),key=url.pathname;
    if(url.origin!=='http://offline.test') throw Error(`Unexpected external request: ${url}`);
    if(key==='/map')return route.fulfill({path:path.join(dist,'index.html')});
    if(key==='/preview')return route.fulfill({json:{management:false}});
    if(key==='/maps')return route.fulfill({json:installed});
    if(key.startsWith('/tiles/')) {
      requests.push(key);
      if(key.includes('/a-west-sparse/'))return route.fulfill({status:404});
      if(corrupt && key.includes('/east/'))return route.fulfill({status:500,body:'Integrity'});
      if(key.includes('/dem/')){const body=Buffer.from(dem,'base64');tileBytes+=body.length;return route.fulfill({contentType:'image/png',body});}
      tileBytes+=vector.length;
      return route.fulfill({contentType:'application/vnd.mapbox-vector-tile',body:vector});
    }
    if(/^\/(assets|fonts)\/[\w.-]+$/.test(key))return route.fulfill({path:path.join(dist,key)});
    return route.fulfill({status:404});
  });
  await page.goto(`http://offline.test/map?archive=${terrainOnly?'dem':'west'}`);
  await page.locator('.maplibregl-canvas').waitFor();
  await page.getByText('Drawing map…',{exact:true}).waitFor({state:'hidden'});
  await page.waitForFunction(()=>!document.querySelector('[role=alert]'));
  assert.ok(requests.some(x=>x.includes(terrainOnly?'/dem/':'/west/')));
  await page.locator('.maplibregl-canvas').evaluate(canvas=>canvas.dataset.identity='original');
  const credits=page.getByRole('button',{name:'Sources',exact:true});
  if(width<600)await credits.tap();else await credits.click();
  const dialog=page.getByRole('dialog',{name:'Map sources'});
  await dialog.getByText('Local elevation producers',{exact:true}).waitFor();
  assert.equal((await dialog.innerText()).includes('OpenStreetMap'),!terrainOnly);
  await dialog.getByRole('button',{name:'Close'}).click();
  const tilt=page.getByRole('button',{name:'Tilt map',exact:true});
  if(width<600)await tilt.tap();else await tilt.click();await page.waitForFunction(()=>document.querySelector('[aria-label="Tilt map"]').getAttribute('aria-pressed')==='true');
  await page.locator('.maplibregl-canvas').focus();
  await page.keyboard.press('Shift+ArrowRight');
  await page.waitForFunction(()=>document.querySelector('.maplibregl-ctrl-compass .maplibregl-ctrl-icon').style.transform.includes('rotateZ(-15deg)'));
  const orientation=await page.locator('.maplibregl-ctrl-compass .maplibregl-ctrl-icon').getAttribute('style');
  if(terrainOnly) {
    await page.getByText('Terrain only installed · no streets or places',{exact:true}).waitFor();
    assert.equal(requests.some(x=>!x.includes('/dem/')),false);
  } else {
    const search=page.getByRole('searchbox');
    async function pin(coordinates) {
      await search.fill(coordinates);await search.press('Enter');
      await page.getByRole('region',{name:'Selected place',exact:true}).waitFor();
    }
    await pin('51.5, -0.5');
    const westPin=await page.getByRole('region',{name:'Selected place',exact:true}).innerText();
    assert.match(westPin,/-0.50000/);
    // Jumping across the seam no longer destroys the map, tilt or selected pin.
    await page.getByRole('combobox',{name:'Go to installed coverage',exact:true}).selectOption('east');
    assert.equal(await page.getByRole('region',{name:'Selected place',exact:true}).innerText(),westPin);
    assert.equal(await tilt.getAttribute('aria-pressed'),'true');
    assert.equal(await page.locator('.maplibregl-ctrl-compass .maplibregl-ctrl-icon').getAttribute('style'),orientation);
    await page.waitForFunction(()=>document.querySelector('.credits').textContent.includes('OpenStreetMap'));
    await pin('51.5, 0.5');
    assert.equal(await page.locator('.map-pin').count(),1);
    assert.ok(requests.some(x=>x.includes('/east/')));
    assert.ok(requests.some(x=>x.includes('/a-west-sparse/')));
    assert.ok(requests.some(x=>x.includes('/dem/')));
    assert.equal(await page.locator('.maplibregl-canvas').getAttribute('data-identity'),'original');
    await page.screenshot({path:path.resolve(__dirname,`../target/atlas-viewer-${width}-seam.png`)});
    if(width<600)await tilt.tap();else await tilt.click();
    // Wrapped coverage can be visited from either side without a maxBounds trap.
    await pin('55, 179');await pin('55, -179');
    assert.equal(await page.locator('.maplibregl-canvas').getAttribute('data-identity'),'original');
    await page.getByRole('button',{name:'Clear selection',exact:true}).click();
    // A transport/integrity failure must remain explicit, not become an empty gap.
    corrupt=true;
    await pin('52.7, 3.7');
    await page.getByRole('alert').filter({hasText:'Some map data could not be displayed.'}).waitFor();
  }
  assert.deepEqual(errors,[]);
  assert.equal(await page.locator('details,summary').count(),0);
  assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
  const screenshot=path.resolve(__dirname,`../target/atlas-viewer-${width}-${terrainOnly?'terrain':'map'}.png`);
  await page.screenshot({path:screenshot});
  console.log(JSON.stringify({width,hasTouch:width<600,terrainOnly,leaves:installed.length,tileRequests:requests.length,tileBytes,elapsedMs:Date.now()-started,screenshot,heap:await page.evaluate(()=>performance.memory?.usedJSHeapSize)}));
  await context.close();
}
(async()=>{
  const browser=await chromium.launch({executablePath:process.env.CHROMIUM_PATH,chromiumSandbox:true,args:['--enable-unsafe-swiftshader']});
  try { await exercise(browser,1280);await exercise(browser,390);await exercise(browser,390,true); }
  finally { await browser.close(); }
})().catch(error=>{console.error(error);process.exitCode=1;});
