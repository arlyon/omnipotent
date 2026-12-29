// Production UI, with a large deterministic device catalogue and controlled transfers.
const assert = require('node:assert/strict');
const path = require('node:path');
const { chromium } = require(process.env.PLAYWRIGHT_PATH || 'playwright');
const dist = path.resolve(__dirname, '../web/library/dist');

async function exercise(browser, width, reducedMotion) {
  const page = await browser.newPage({ viewport:{width,height:850}, hasTouch:width<600, reducedMotion, serviceWorkers:'block' });
  page.setDefaultTimeout(6000);
  const errors=[];
  page.on('pageerror', e=>errors.push(e.message));
  const MiB=1024**2;
  const source={url:'https://example.org',publisher:'publisher',sequence:1};
  const release={id:'atlas',generation:1,sha256:'a'.repeat(64),bytes:1024,summary:{title:'Island atlas',kind:'map'}};
  const item={publisher:source.publisher,source:source.url,release,compatible:true,required:1024,blocked:false};
  const installedRelease={id:'guide',generation:2,bytes:42*MiB,summary:{title:'Coastal guide',kind:'article'}};
  const installed={publisher:source.publisher,release:installedRelease,auto:false};
  const usage={format_version:1,device:{platform:'Test host',software:'Test library',version:'1.2.3',image_sha256:null},
    bundles:[{id:installedRelease.id,generation:2,bytes:installedRelease.bytes,articles:12,rows:24,
      sections:{records:34*MiB,routing:MiB,codebooks:MiB,codes:MiB,vectors:MiB,norms:MiB,mappings:MiB,directory:MiB,dictionary:MiB}}],
    cache_bytes:MiB,workspace_bytes:2*MiB,decoder_bytes:MiB,
  };
  const available=[item,...Array.from({length:999},(_,n)=>({...item,release:{...release,id:`map-${n}`,summary:{kind:'map',title:`Region ${String(n).padStart(3,'0')}`,geography:['Europe',n%2?'France':'Germany'],subjects:['geography'],capabilities:[n%2?'map.elevation':'map.render']}}}))];
  const catalog={queue:{paused:false,items:[],reserved:0},pages:1,capacity:3072*MiB,free:3030*MiB,partial:0,sources:[source],installed:[installed],available};
  const calls=[];
  let finish=false;
  await page.route('**/*', async route=>{
    const req=route.request(), key=new URL(req.url()).pathname;
    if(key==='/settings')return route.fulfill({path:path.join(dist,'index.html')});
    if(key==='/preview')return route.fulfill({json:{management:true,registry_only:true}});
    if(key==='/status')return route.fulfill({json:{wifi:{state:'unsupported'},battery:{state:'unsupported'}}});
    if(key==='/library/usage')return route.fulfill({json:usage});
    if(key==='/library/plan') {
      const members=req.postDataJSON();
      return route.fulfill({json:{download:100,required:catalog.capacity+1,fits:false,missing:[],leaves:members.map(m=>({...m,generation:1,sha256:release.sha256,bytes:100,required:catalog.capacity+1,installed:false,blocked:false}))}});
    }
    if(key==='/library/search')return route.fulfill({json:[]});
    if(key==='/models'){
      const revision='8ed288026e23958ad9dfa92d53ed773a8eee7125';
      return route.fulfill({json:[{collection:'local-chat',generation:1,revision,
        origin_uri:`https://huggingface.co/LiquidAI/LFM2.5-1.2B-Instruct-GGUF/tree/${revision}`,
        files:[{id:0,path:'LFM2.5-1.2B-Instruct-Q5_K_M.gguf',bytes:862*MiB}]}]});
    }
    if(key==='/library'){
      if(req.method()==='POST'){
        const cmd=req.postDataJSON(); calls.push(cmd.action);
        if(cmd.action==='enqueue'||cmd.action==='edit_download'){
          if(cmd.action==='enqueue')catalog.queue.items=[{target:cmd.items[0],progress:0,bytes:1024,paused:false,error:null}];
          else{assert.equal(cmd.operation,'retry');catalog.queue.items[0].paused=false;}
          catalog.busy='Downloading';catalog.transfer={job:calls.length,id:'atlas',generation:1,bytes:512,total:1024,phase:'downloading'};
        }else if(cmd.action==='cancel'){
          assert.equal(cmd.job,catalog.transfer.job);catalog.queue.items=[];catalog.busy=catalog.transfer=null;
        }else if(cmd.action==='pause'){
          assert.equal(cmd.job,catalog.transfer.job);catalog.busy=catalog.transfer=null;item.staged=512;catalog.queue.items[0].paused=true;catalog.queue.items[0].progress=512;
        }else if(cmd.action==='refresh')await new Promise(resolve=>setTimeout(resolve,400));
      }else if(finish&&catalog.transfer){
        catalog.busy=catalog.transfer=null;catalog.queue.items=[];catalog.installed=[installed,{publisher:item.publisher,release,auto:false}];
        catalog.free=catalog.capacity-installedRelease.bytes-release.bytes;delete item.staged;
      }else if(!calls.length)await new Promise(resolve=>setTimeout(resolve,300));
      return route.fulfill({json:catalog});
    }
    if(key.startsWith('/model/')){errors.push(`Legacy model request: ${key}`);return route.abort();}
    if(/^\/(assets|fonts)\/[\w.-]+$/.test(key))return route.fulfill({path:path.join(dist,key)});
    return route.fulfill({status:404});
  });
  await page.goto('http://localhost/settings#collections');
  const button=name=>page.getByRole('button',{name,exact:true});
  const section=async name=>{
    await page.getByRole('link',{name,exact:true}).click();
    await page.getByRole('heading',{name,exact:true}).waitFor();
    assert.equal(await page.locator('.list > section:visible').count(),1);
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
  };
  await page.getByText('Opening library…').waitFor();
  await page.getByText('1,000 available').waitFor();
  await button('Places & packs').click();
  await page.getByRole('heading',{name:'Choose a place. Take it with you.'}).waitFor();
  assert.equal(await page.locator('.places article').count(),24);
  await page.getByLabel('Geography',{exact:true}).selectOption('France');
  await page.getByText('499 places · page 1 of 21',{exact:true}).waitFor();
  await button('Maps only').click();
  await page.getByText('No published coverage matches this selection. Try another geography or layer.').waitFor();
  await button('Terrain only').click();
  assert.equal(await page.locator('.places article').count(),24);
  await page.getByLabel('Include Region 001',{exact:true}).check();
  await button('Review selection').click();
  await page.getByRole('heading',{name:'Installation plan',exact:true}).waitFor();
  assert.equal(await button('Download remaining').isDisabled(),true);
  await page.getByText('Not enough free space for this selection.').waitFor();
  await button('Dismiss').click();
  await button('Next places').click();
  await page.getByText('499 places · page 2 of 21',{exact:true}).waitFor();
  await section('Sources');await section('Collections');
  await page.getByText('499 places · page 2 of 21',{exact:true}).waitFor();
  await button('All collections').click();
  const list=page.locator('.viewport');
  const end=button(/Region 998/);
  await list.evaluate(el=>el.scrollTop=el.scrollHeight);
  await end.waitFor();
  assert.ok(await list.locator('.record').count()<30);
  const top=await list.evaluate(el=>el.scrollTop);
  await end.click();
  await page.getByRole('dialog',{name:'Region 998'}).waitFor();
  await page.keyboard.press('Escape');
  await section('Models');
  await button('Change Summaries & chat').click();
  assert.ok(await page.getByRole('radio',{name:/Automatic/}).isChecked());
  const option=page.getByRole('radio',{name:/Q5_K_M.*862 MiB/});
  await option.check();await page.keyboard.press('Escape');
  await button('Change Summaries & chat').click();assert.equal(await option.isChecked(),false);
  await option.check();await button('Use selected model').click();
  await page.getByText(/local-chat · LFM2.5 1.2B · Q5_K_M/).waitFor();
  await section('Collections');
  await end.waitFor();
  assert.equal(await list.evaluate(el=>el.scrollTop),top);
  await list.evaluate(el=>el.scrollTop=0);
  await button(/Island atlas/).click();
  assert.match(await page.getByRole('dialog').innerText(),/Map · Generation 1/);
  await button('Download').click();await section('Downloads');
  const progress=page.getByRole('progressbar',{name:'Downloaded bytes for Island atlas'});
  await progress.waitFor();assert.equal(await progress.getAttribute('aria-valuenow'),'512');
  page.once('dialog',dialog=>dialog.accept());await button('Cancel').click();
  await page.getByText('No downloads in progress.').waitFor();
  assert.equal(await page.locator('dialog[open]').count(),0);
  await section('Collections');await button(/Island atlas/).click();await button('Download').click();await section('Downloads');
  await button('Pause').click();await page.getByText(/Paused/).waitFor();
  await button('Resume').click();await progress.waitFor();finish=true;
  await section('Collections');await button('Installed · 2').click();
  await page.getByText(/Ready to use/).waitFor();
  await button('Options for Island atlas').click();await button('Remove download').waitFor();
  await page.getByLabel('Automatic updates for Island atlas').waitFor();await page.keyboard.press('Escape');
  await section('Sources');await button('+ Add source').click();await page.getByLabel(/Index URL/).waitFor();
  await page.keyboard.press('Escape');await button('Refresh https://example.org').click();
  await page.getByText('Refreshing…').waitFor();await page.getByText('Signature verified').waitFor();
  assert.deepEqual(calls,['enqueue','cancel','enqueue','pause','edit_download','refresh']);
  await section('Storage');
  const storage=page.locator('#storage');await storage.getByText(/2.96 GiB free/).waitFor();
  assert.equal(await storage.getByText(/Temporary files/).count(),0);
  await button(/^Reference/).press('Enter');
  await button(/^Coastal guide/).press('Enter');
  const info=page.getByRole('dialog');await info.getByText('Vector codes').waitFor();
  assert.match(await info.innerText(),/34 MiB/);assert.match(await info.innerText(),/5 MiB/);
  await page.keyboard.press('Escape');await page.keyboard.press('Escape');
  await section('Device information');await page.getByText('Test host').waitFor();
  await button(/^Search memory/).press('Space');await page.getByText('Article decoder').waitFor();await page.keyboard.press('Escape');
  await section('Collections');await button('Browse').click();
  await page.getByLabel('Search collections').fill('unrelated');
  await section('Models');await button('Browse models').click();
  await page.getByText(/No more models available/).waitFor();
  assert.equal(await page.getByLabel('Search collections').inputValue(),'');
  await button('Filters · 1').click();assert.equal(await page.getByLabel('Content type').inputValue(),'model');
  await page.keyboard.press('Escape');await section('Preferences');
  assert.equal(await page.locator('.directory details,.directory summary').count(),0);
  assert.deepEqual(errors,[]);await page.close();
}
(async()=>{
  const browser=await chromium.launch({chromiumSandbox:true,executablePath:process.env.CHROMIUM_PATH});
  try{await exercise(browser,1280,'no-preference');await exercise(browser,375,'reduce');}
  finally{await browser.close();}
})().catch(error=>{console.error(error);process.exitCode=1;});
