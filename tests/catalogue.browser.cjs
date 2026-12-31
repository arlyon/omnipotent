// Run after compiling omnipotent-pack, library_preview and web/library. Exercises
// real signed publishers and the production browser, not mocked release data.
const assert = require('node:assert/strict');
const {spawn, execFileSync} = require('node:child_process');
const {generateKeyPairSync} = require('node:crypto');
const {once} = require('node:events');
const {createServer} = require('node:http');
const fs = require('node:fs');
const path = require('node:path');
const {chromium} = require(process.env.PLAYWRIGHT_PATH || 'playwright');
const root = path.resolve(__dirname, '..');
const bin = path.resolve(process.env.CARGO_TARGET_DIR || path.join(root,'target'),'debug');
const tmp = fs.mkdtempSync(path.join(bin,'catalogue-'));
const run = (...args) => execFileSync(path.join(bin,'omnipotent-pack'),args,{cwd:tmp});
const write = (file,data) => fs.writeFileSync(path.join(tmp,file),Buffer.isBuffer(data)?data:JSON.stringify(data));
const read = file => JSON.parse(fs.readFileSync(path.join(tmp,file)));
const metadata = (id,title,kind) => ({id,title,kind,creator:'Field survey',description:'Coastal reference',tags:['coast'],provenance:{language:'en',licenses:[{identifier:'CC0-1.0',attribution:'Fixture survey'}],extra:{}}});
const requests=[];
const host=createServer((req,res)=>{
  if(!/^\/(atlas|curator)\/(index.json|objects\/sha256\/[0-9a-f]{2}\/[0-9a-f]{64}|pages\/[0-9a-f]{64}.json)$/.test(req.url)){res.writeHead(404).end();return;}
  requests.push(req.url);res.end(fs.readFileSync(path.join(tmp,req.url)));
});
function publish(source,id,bytes,meta){
  write('input',bytes);write('metadata',meta);
  run('registry','stage','--root',source,'--key',source+'.der','--id',id,'--input','input','--manifest','metadata');
  return {publisher:read(source+'/index.json').index.publisher,id};
}
async function test(){
  let browser,device,site;
  try {
    for(const name of ['atlas','curator'])write(name+'.der',generateKeyPairSync('ed25519').privateKey.export({type:'pkcs8',format:'der'}));
    const native=Buffer.alloc(512);native.write('PMTiles\x03');
    [127,5,132,2,134,0,134,378].forEach((n,i)=>native.writeBigUInt64LE(BigInt(n),8+i*8));
    native.set([1,1,1,0,1],97);native.set([1,0,1,1,1],127);native.write('{}',132);
    const west=publish('atlas','west',native,metadata('west','Western shore','map'));
    const east=publish('atlas','east',native,metadata('east','Eastern shore','map'));
    function pack(id,title,members){
      const manifest=metadata(id,title,'pack');write('pack.json',{manifest,members});
      run('pack','--input','pack.json','--output',id+'.omnibin');
      return publish('curator',id,fs.readFileSync(path.join(tmp,id+'.omnibin')),manifest);
    }
    const coast=pack('coast','Coastal maps',[west,east]);
    const trip=pack('trip','Expedition',[coast,west]);
    // A membership list larger than the HTTP input buffer stays inline.
    const world=pack('world','World',Array.from({length:250},(_,i)=>({publisher:west.publisher,id:`region-${i}`})));
    assert.equal(read('curator/index.json').index.pages,undefined);
    assert.equal(read('curator/index.json').index.collections.length,3);
    fs.mkdirSync(path.join(tmp,'store'));write('store/library.json',{sources:[],installed:[],hidden:false});
    host.listen(0,'127.0.0.1');await once(host,'listening');
    device=spawn(path.join(bin,'examples/library_preview'),['--registry','0','store'],{cwd:tmp,stdio:['ignore','pipe','inherit']});
    const origin=(await once(device.stdout,'data'))[0].toString().trim();
    const request=async(route,data)=>{
      const reply=await fetch(origin+route,data?{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(data)}:{});
      assert.equal(reply.status,200,route);return reply.json();
    };
    const rpc=async(name,args)=>(await request('/mcp',{jsonrpc:'2.0',id:1,method:'tools/call',params:{name,arguments:args}})).result.structuredContent;
    for(const name of ['curator','atlas']){
      let state=await request('/library',{action:'add',url:`http://127.0.0.1:${host.address().port}/${name}`});
      while(state.busy){await new Promise(resolve=>setTimeout(resolve,50));state=await request('/library');}
      assert.equal(state.error,null);
      if(name==='curator')assert.equal((await rpc('resolve_pack',trip)).missing.length,2);
    }
    assert.equal((await rpc('list_pack_members',world)).members.length,250);
    const plan=await rpc('resolve_pack',trip);
    assert.deepEqual(plan.leaves.map(l=>l.id),['west','east']);
    assert.deepEqual(plan,await request('/library/plan',[trip]));
    assert.equal((await rpc('search_catalog',{query:'shore',language:'en'})).collections.length,2);
    assert.equal((await rpc('get_collection',west)).release.summary.provenance.licenses[0].identifier,'CC0-1.0');
    process.env.OMNIPOTENT_DEVICE=origin;
    process.chdir(path.join(root,'web/library'));
    const {preview}=await import('../web/library/node_modules/vite/dist/node/index.js');
    site=await preview({preview:{host:'127.0.0.1',port:0}});
    browser=await chromium.launch({chromiumSandbox:true,executablePath:process.env.CHROMIUM_PATH});
    const page=await browser.newPage({viewport:{width:375,height:800},acceptDownloads:true});
    const errors=[];page.on('pageerror',e=>errors.push(e.message));
    await page.goto(site.resolvedUrls.local[0]+'settings#collections');
    const button=name=>page.getByRole('button',{name,exact:true});
    for (const touch of [false,true]) {
      const context=await browser.newContext({viewport:touch?{width:390,height:844}:{width:1365,height:900},hasTouch:touch,isMobile:touch});
      const atlas=await context.newPage();
      atlas.on('pageerror',e=>errors.push(e.message));
      await atlas.goto(site.resolvedUrls.local[0]+'settings#collections');
      await atlas.getByRole('button',{name:'Places & packs',exact:true}).click();
      await atlas.getByRole('heading',{name:'Choose a place. Take it with you.'}).waitFor();
      const expedition=atlas.locator('article').filter({has:atlas.getByText('Expedition',{exact:true})});
      await expedition.getByRole('button',{name:'Explore pack',exact:true}).click();
      const coastal=atlas.locator('article').filter({has:atlas.getByText('Coastal maps',{exact:true})});
      await coastal.getByRole('button',{name:'Explore pack',exact:true}).click();
      await atlas.getByLabel('Include Western shore',{exact:true}).check();
      await atlas.getByRole('button',{name:'Review selection',exact:true}).click();
      await atlas.getByRole('heading',{name:'Installation plan',exact:true}).waitFor();
      await atlas.getByRole('button',{name:'Dismiss',exact:true}).click();
      await atlas.getByRole('button',{name:'Terrain only',exact:true}).click();
      await atlas.getByText('No published coverage matches this selection. Try another geography or layer.',{exact:true}).waitFor();
      await atlas.getByRole('button',{name:'Review this pack',exact:true}).click();
      await atlas.getByRole('alert').filter({hasText:'No collections provide the selected layer.'}).waitFor();
      await atlas.getByRole('button',{name:'Maps only',exact:true}).click();
      await atlas.getByRole('button',{name:'Review selection',exact:true}).click();
      await atlas.getByRole('button',{name:'Dismiss',exact:true}).click();
      await atlas.getByLabel('Include Western shore',{exact:true}).waitFor();
      await atlas.getByRole('button',{name:'All collections',exact:true}).click();
      await atlas.getByRole('button',{name:'Places & packs',exact:true}).click();
      await atlas.getByLabel('Include Western shore',{exact:true}).waitFor();
      assert.ok(await atlas.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
      const evidence=process.env.ATLAS_EVIDENCE_DIR || tmp;
      fs.mkdirSync(evidence,{recursive:true});
      await atlas.screenshot({path:path.join(evidence,touch?'atlas-touch.png':'atlas-desktop.png'),fullPage:true});
      await atlas.locator('article').first().scrollIntoViewIfNeeded();
      assert.ok(await atlas.locator('article').first().getByRole('button',{name:'Review download'}).isVisible());
      await atlas.screenshot({path:path.join(evidence,touch?'atlas-touch-cards.png':'atlas-desktop-cards.png'),fullPage:true});
      await context.close();
    }
    await button('Filters').click();
    const sources=page.getByLabel('Source',{exact:true});
    await sources.selectOption(`http://127.0.0.1:${host.address().port}/atlas`);
    await page.getByLabel('Capability',{exact:true}).selectOption('search.geo');
    await page.getByLabel('Language',{exact:true}).selectOption('en');
    await button('Show results').click();
    await page.getByLabel('Search collections').fill('shore');
    await page.getByText('2 available',{exact:true}).waitFor();
    await page.locator('#offers .record').first().click();
    await page.getByText(/Fixture survey/).first().waitFor();
    await button('Close').click();
    await button('Select').click();
    await page.getByLabel('Select Western shore').check();
    await button('Create pack').click();
    await page.getByLabel('Pack name').fill('My tour');await page.getByLabel('Collection ID').fill('my-tour');
    const saving=page.waitForEvent('download');await button('Export OMNIBIN').click();
    const download=await saving;await download.saveAs(path.join(tmp,'personal.omnibin'));
    const inspected=JSON.parse(run('registry','inspect','--input','personal.omnibin'));
    assert.equal(inspected.id,'my-tour');assert.deepEqual(inspected.summary.members,[west]);
    run('registry','stage','--root','curator','--key','curator.der','--id','my-tour','--input','personal.omnibin');
    const entries=read('curator/index.json').index.collections;
    assert.equal(requests.some(url=>url.includes('/pages/')),false);
    assert.deepEqual(entries.find(r=>r.id==='my-tour').summary.members,[west]);
    await button('Cancel').click();await button('Clear filters').click();
    await page.getByLabel('Search collections').fill('Expedition');
    await page.getByText('1 available',{exact:true}).waitFor();
    await page.locator('#offers .record').click();
    await request('/library',{action:'pause_queue',paused:true});
    await button('Review pack').click();await button('Download remaining').click();
    await button('Downloads · 2 →').click();await button('Resume all').waitFor();
    await button('Move Eastern shore earlier').click();
    await page.locator('#downloads .item').first().filter({hasText:'Eastern shore'}).waitFor();
    await page.goto('about:blank');
    const stopped=once(device,'exit');device.kill();await stopped;
    device=spawn(path.join(bin,'examples/library_preview'),['--registry',new URL(origin).port,'store'],{cwd:tmp,stdio:['ignore','pipe','inherit']});
    assert.equal((await once(device.stdout,'data'))[0].toString().trim(),origin);
    await page.goto(site.resolvedUrls.local[0]+'settings#downloads');await button('Resume all').waitFor();
    const saved=await request('/library');
    assert.deepEqual(saved.queue.items.map(i=>i.target.id),['east','west']);
    assert.equal(saved.queue.reserved,plan.required);
    assert.equal((await rpc('plan_install',{members:[trip]})).required,0);
    assert.equal(requests.filter(url=>url.includes('/objects/')).length,0);
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
    const accepted=page.waitForResponse(r=>r.url().endsWith('/library') && r.request().method()==='POST');
    await button('Resume all').click();assert.equal((await accepted).status(),200);
    // No Settings poll may be needed to start the second transfer.
    await page.goto('about:blank');
    await new Promise((resolve,reject)=>{const end=Date.now()+10000;const t=setInterval(()=>{
      if(requests.filter(u=>u.includes('/objects/')).length===2){clearInterval(t);resolve();}
      else if(Date.now()>end){clearInterval(t);reject(Error('Queue stalled without a client'));}
    },100)});
    await page.goto(site.resolvedUrls.local[0]+'settings#collections');
    await button('Installed · 2').click();
    await page.locator('#collections .entry').filter({hasText:'Western shore'}).waitFor();
    assert.equal(requests.filter(url=>url.includes('/objects/')).length,2);
    assert.equal((await rpc('plan_install',{members:[trip]})).download,0);
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
    assert.deepEqual(errors,[]);
    console.log('Cross-publisher search, export, re-publication, MCP and verified downloads passed.');
    console.log(JSON.stringify({fixtureLeaves:plan.leaves.map(({id,bytes,required})=>({id,bytes,required})),download:plan.download,required:plan.required,objectRequests:requests.filter(url=>url.includes('/objects/')).length}));
  }finally{
    await browser?.close();await site?.close();device?.kill();host.close();
    fs.rmSync(tmp,{recursive:true,force:true});
  }
}
test().catch(error=>{console.error(error);process.exitCode=1;});
