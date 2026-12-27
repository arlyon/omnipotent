const assert=require('node:assert/strict');
const {chromium}=require(process.env.PLAYWRIGHT_PATH||'playwright');
const base=(process.env.SITE_URL||'http://127.0.0.1:8000')+'/studies/sections/';
(async()=>{
  const browser=await chromium.launch({chromiumSandbox:true,executablePath:process.env.CHROMIUM_PATH});
  try{
    const page=await browser.newPage({viewport:{width:1440,height:900},reducedMotion:'reduce'});
    const issues=[];
    page.on('pageerror',e=>issues.push(e.message));
    page.on('response',r=>{if(r.status()>=400)issues.push(`${r.status()} ${r.url()}`);});
    const ready=async(f,n)=>{
      await f.locator('body > section[data-ready],body > section[data-error]').nth(n-1).waitFor({state:'attached'});
      assert.equal(await f.locator('body > section[data-error]').count(),0);
    };
    await page.goto(base+'?section=hero&p=baaaaaaaaa&colour=Original');
    const view=page.frameLocator('.pane iframe').first();
    await ready(view,1);
    await view.locator('[data-seated]').waitFor({timeout:60000});
    for(const [id,font] of Object.entries({libre:'Libre Baskerville',schibsted:'Schibsted Grotesk',work:'Work Sans',plex:'IBM Plex Sans',allo:'Allo'})){
      await page.selectOption('#font',id);
      await view.locator(`html[data-font=${id}]`).waitFor();
      const loaded=await view.locator('h1').evaluate(async(h,name)=>{
        const faces=await document.fonts.load(`400 48px "${name}"`);
        return faces.length>0 && getComputedStyle(h).fontFamily.includes(name);
      },font);
      assert.ok(loaded,font);
      if(process.env.SCREENSHOT_DIR)await view.locator('.hero').screenshot({path:`${process.env.SCREENSHOT_DIR}/${id}.png`});
    }
    assert.deepEqual(await page.locator('#weight,#rond,#opsz').evaluateAll(nodes=>nodes.map(n=>[n.min,n.max])),[['100','900'],['0','100'],['9','32']]);
    assert.equal(await page.inputValue('#rond'),'50');
    assert.ok(await page.isDisabled('#opsz'));
    await page.uncheck('#auto-opsz');
    await page.fill('#opsz-value','25');
    await page.locator('#axes summary').click();
    await page.check('#ss01');
    const title=view.locator('h1');
    const samples=[];
    for(const radius of [0,100]){
      await page.fill('#rond-value',String(radius));
      await title.evaluate(async(h,n)=>{
        for(let i=0;i<100;i++){
          const c=getComputedStyle(h);
          if(c.fontVariationSettings.includes(`"ROND" ${n}`)&&c.fontVariationSettings.includes('"opsz" 25')&&c.fontFeatureSettings.includes('ss01'))return;
          await new Promise(requestAnimationFrame);
        }
        throw Error('Allo settings did not reach the heading');
      },radius);
      samples.push(await title.screenshot());
    }
    assert.ok(!samples[0].equals(samples[1]),'Allo rounding changes rendered pixels');
    await page.reload();await ready(view,1);
    assert.equal(await page.inputValue('#rond'),'100');
    assert.equal(await page.inputValue('#opsz'),'25');
    assert.ok(await page.isChecked('#ss01'));
    await page.click('#reset-type');
    assert.ok(await page.isChecked('#auto-opsz'));
    assert.equal(await page.inputValue('#rond'),'50');
    assert.ok(!await page.isChecked('#ss01'));
    console.log('PASS: Allo roundness pixels, optical sizing, alternate, persistence and reset');
    await page.selectOption('#font','original');
    assert.deepEqual(await page.locator('#weight option').allTextContents(),['500','600']);
    assert.equal(await page.locator('#wdth,#style').count(),0);
    await page.click('#menu');
    await page.click('#show-type');
    assert.ok(await page.locator('#font:focus').count());
    const canvas=await view.locator('.cad canvas').elementHandle();
    for(const id of ['libre','schibsted','work','plex']){
      await page.selectOption('#font',id);
      await page.selectOption('#style','italic');
      await view.locator(`html[data-font=${id}]`).waitFor();
      await view.locator('h1').evaluate(async h=>{
        await document.fonts.ready;
        if(getComputedStyle(h).fontStyle!=='italic') throw Error('Italic not applied');
        const family=getComputedStyle(h).fontFamily.split(',')[0].replaceAll('"','');
        const loaded=await document.fonts.load(`italic 400 48px "${family}"`);
        if(!loaded.some(face=>face.style==='italic'))throw Error('Missing true italic '+family);
      });
    }
    for(const [id,value] of Object.entries({weight:'437.5',wdth:'87.5',leading:'1.15',words:'0.045',tracking:'-0.031'})){
      await page.fill(`#${id}-value`,value);
      await page.locator(`#${id}-value`).press('Enter');
    }
    await page.waitForURL(/tracking=-31/);
    const metrics=h=>{
      const s=getComputedStyle(h);
      const r=document.createRange();r.selectNodeContents(h);
      return [s.fontStyle,s.fontWeight,s.fontStretch,Math.round(parseFloat(s.lineHeight)/parseFloat(s.fontSize)*100),[...r.getClientRects()].reduce((n,x)=>n+x.width,0)];
    };
    const narrow=await view.locator('h1').evaluate(metrics);
    assert.deepEqual(narrow.slice(0,4),['italic','437.5','87.5%',115]);
    await page.fill('#wdth-value','100');
    await view.locator('h1').evaluate(async h=>{
      while(getComputedStyle(h).fontStretch!=='100%') await new Promise(requestAnimationFrame);
      await document.fonts.ready;
    },null,{timeout:5000});
    assert.ok((await view.locator('h1').evaluate(metrics))[4]>narrow[4],'wider glyphs at 100%');
    await page.fill('#wdth-value','87.5');
    assert.ok(await canvas.evaluate(node=>node.isConnected));
    await page.reload();
    await ready(view,1);
    assert.equal(await page.inputValue('#wdth-value'),'87.5');
    assert.deepEqual((await view.locator('h1').evaluate(metrics)).slice(0,4),narrow.slice(0,4));
    await page.click('#reset-type');
    await page.waitForURL(url=>!url.searchParams.has('weight')&&!url.searchParams.has('wdth'));
    assert.equal(await page.inputValue('#weight'),'400');
    assert.equal(await page.inputValue('#style'),'normal');
    assert.equal(await page.inputValue('#wdth'),'100');
    console.log('PASS: real italic faces, static weights, fractional axes, layout, canvas continuity, URL and reset');
    await page.click('#finishes [title=Marine]');
    await view.locator('a[href*="colour=Marine"]').first().waitFor();
    await page.locator('#list button').filter({hasText:'Possibilities'}).click();
    await view.locator('[data-item=Games]').click();
    await page.waitForURL(/items=Games/);
    await page.click('[data-mode=compare]');
    await ready(page.frameLocator('.pane iframe').nth(1),1);
    await view.locator('[data-item=Books]').click();
    await page.waitForURL(/items=Games%2CBooks/);
    await page.click('[data-mode=single]');
    await view.locator('.configure').click();
    await page.waitForURL(/section=configure/);
    await ready(view,1);
    const studio=new URL(await view.locator('[data-workbench=build]').first().getAttribute('href'),page.url());
    assert.equal(studio.searchParams.get('finish'),'Marine');
    assert.equal(studio.searchParams.get('items'),'Games,Books');
    console.log('PASS: five local typefaces, finish, comparison, selection and Configure handoff');
    for(const v of 'abc'){
      await page.goto(`${base}preview.html?mode=page&p=${v.repeat(10)}&colour=Camo`);
      await ready(page,10);
      for(const width of [1440,390]){
        await page.setViewportSize({width,height:900});
        await page.evaluate(async()=>{await document.fonts.ready;await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));});
        const spills=await page.evaluate(()=>[...document.querySelectorAll('body>section')].filter(s=>s.scrollWidth>s.clientWidth+1).map(s=>s.dataset.key));
        assert.deepEqual(spills,[],`overflow ${v} ${width}`);
      }
      await page.setViewportSize({width:1440,height:900});
      console.log(`PASS: page ${v} · all ten sections mounted, desktop and mobile`);
    }
    for(const v of 'def'){
      await page.goto(`${base}preview.html?section=hero&v=${v}&colour=Camo`);
      await page.frameLocator('iframe').locator('h1').first().waitFor();
    }
    console.log('PASS: all three original heroes');
    await page.goto(base+'preview.html?mode=curated&colour=Original');
    await ready(page,10);
    const section=key=>page.locator(`section[data-key=${key}]`);
    assert.deepEqual(await page.locator('body > section').evaluateAll(nodes=>nodes.map(n=>n.dataset.key)),
      ['hero','content','search','energy','paths','indexes','format','hardware','device','configure']);
    const estimate=section('energy').locator('.estimate');
    const life=section('configure').locator('.life');
    assert.equal(await estimate.textContent(),'219 days');
    await section('energy').locator('[data-part=sleep]').press('ArrowRight');
    assert.notEqual(await estimate.textContent(),'219 days');
    assert.equal(await life.textContent(),await estimate.textContent());
    await section('content').locator('[data-item=Games]').click();
    assert.match(await section('configure').locator('.items span').textContent(),/Games/);
    await section('device').scrollIntoViewIfNeeded();
    const firmware=section('device').locator('.runtime[data-status=ready]');
    await firmware.waitFor({timeout:60000});
    const host=await firmware.locator('iframe').elementHandle();
    await page.locator('.product-nav [title=Camo]').click();
    await firmware.waitFor();
    assert.equal(await host.evaluate(el=>el.isConnected),true);
    assert.equal((await page.locator('.product-nav').boundingBox()).y,0);
    await section('configure').locator('.part').first().press('Enter');
    await page.waitForURL(/cells=2/);
    assert.equal(await life.textContent(),await estimate.textContent());
    const selection=new URL(await section('configure').locator('.bench').getAttribute('href'),page.url()).searchParams;
    assert.equal(selection.get('finish'),'Camo');
    assert.equal(selection.get('battery'),'2');
    assert.equal(selection.get('large'),'1');
    assert.ok(selection.get('items').split(',').includes('Games'));
    for(const width of [1440,390,320]){
      await page.setViewportSize({width,height:860});
      await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))));
      const overflow=await page.evaluate(()=>[...document.querySelectorAll('body>section')].filter(s=>s.scrollWidth>s.clientWidth+1).map(s=>[s.dataset.key,s.scrollWidth]));
      assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),`curated page overflow at ${width}: ${JSON.stringify(overflow)}`);
    }
    console.log('PASS: curated order, schedule → builder, content, firmware continuity, sticky finish and two-sled handoff');
    assert.deepEqual(issues,[]);
  }finally{await browser.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
