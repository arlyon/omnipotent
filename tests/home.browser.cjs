const assert = require('node:assert/strict');
const {chromium} = require(process.env.PLAYWRIGHT_PATH || 'playwright');
const base = process.env.SITE_URL || 'http://127.0.0.1:8000';
(async()=>{
  const browser = await chromium.launch({chromiumSandbox:true,executablePath:process.env.CHROMIUM_PATH});
  try {
    const page=await browser.newPage({viewport:{width:1280,height:840}});
    const errors=[];
    page.on('pageerror',error=>errors.push(error.message));
    page.on('response',response=>{if(response.status()>=400)errors.push(response.url());});
    // Hold the mesh back to verify that the drawing already has its real screen.
    let releaseModel;
    const heldModel=new Promise(resolve=>{releaseModel=resolve;});
    await page.route('**/assembly.glb',async route=>{await heldModel;await route.continue();});
    await page.goto(base,{waitUntil:'domcontentloaded'});
    const section=key=>page.locator(`main > [data-key=${key}]`);
    await page.locator('main > [data-ready]').nth(9).waitFor({state:'attached'});
    assert.equal(await page.locator('h1').count(),1);
    const hero=section('hero');
    const ink=hero.locator('.cad-device canvas');
    await ink.waitFor();
    await hero.locator('.cad-device canvas[aria-label*="Library ready"]').waitFor();
    const pixels=await ink.evaluate(c=>c.toDataURL());
    assert.equal(await hero.locator('.machine[data-seated]').count(),0);
    releaseModel();
    await hero.locator('.machine[data-seated]').waitFor({timeout:60000});
    await ink.waitFor({state:'hidden'});
    assert.equal(await ink.evaluate(c=>c.toDataURL()),pixels);
    const canvas=hero.locator('.machine > canvas');
    const start=await canvas.boundingBox();
    assert.ok(Math.abs(await canvas.evaluate(c=>c.clientHeight/innerHeight)-.765)<.005);
    const covers=hero.locator('.stream .print');
    assert.deepEqual(await covers.evaluateAll(books=>books.map(b=>b.classList[1])),['Game','Map','Tool','Manual']);
    const position=await covers.first().evaluate(el=>el.parentElement.style.transform);
    await page.waitForFunction(before=>document.querySelector('[data-key=hero]').shadowRoot.querySelector('.stream .slot').style.transform!==before,position);
    // The floating canvas intentionally never becomes geometrically stable.
    await page.mouse.move(start.x+start.width/2,start.y+start.height/2);
    await page.mouse.down();
    const held=await canvas.evaluate(el=>el.parentElement.style.transform);
    assert.ok(await canvas.evaluate(async (el,pose)=>{
      await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
      return pose===el.parentElement.style.transform;
    },held));
    await page.mouse.up();
    await page.waitForFunction(before=>document.querySelector('[data-key=hero]').shadowRoot.querySelector('.machine').style.transform!==before,held);
    assert.ok(await canvas.evaluate(c=>c.width>=2*c.clientWidth));
    await page.evaluate(()=>scrollTo({top:300,behavior:'instant'}));
    const scrolled=await canvas.boundingBox();
    assert.ok(scrolled.y<start.y-270);
    assert.equal(await canvas.evaluate(c=>c.clientHeight),Math.round(840*.765));
    assert.equal((await page.locator('.product-nav').boundingBox()).y,0);
    console.log('PASS: public hero, supersampling and natural scroll');
    await canvas.evaluate(c=>c.getContext('webgl2').getExtension('WEBGL_lose_context').loseContext());
    await hero.locator('.machine[data-unavailable][role=img] .cad-device').waitFor();
    assert.equal(await ink.evaluate(c=>c.toDataURL()),pixels);
    assert.equal(await hero.locator('.machine[tabindex]').count(),0);
    const paths=section('paths');
    await paths.locator('.cable').click();
    await paths.locator('.remote-link').waitFor({state:'hidden'});
    assert.equal(await paths.locator('.near-link').first().evaluate(el=>getComputedStyle(el).animationName),'transmit');
    const chart=paths.locator('[data-file="1"]');
    await chart.click();
    await paths.locator('.traffic .requested .Map').waitFor({state:'attached'});
    assert.match(await chart.innerText(),/Open/);
    const peer=paths.locator('[data-node="1"]');
    const finish=(await peer.locator('.identity').innerText()).split(' · ')[1];
    await peer.press('Enter');
    assert.equal(await page.locator('html').getAttribute('data-finish'),finish);
    await paths.locator('.network:not(.moving)').waitFor();
    await paths.locator('[data-node="2"]').click();
    await paths.locator('[data-hop="0"]').click();
    await paths.locator('.network:not(.moving)').waitFor();
    assert.equal(await paths.locator('.plug').getAttribute('aria-checked'),'false');
    assert.match(await chart.innerText(),/Open/);
    await chart.click();
    await paths.locator('dialog[open] select').waitFor();
    await page.keyboard.press('Escape');
    const search=section('search');
    await search.getByRole('searchbox').fill('electricity');
    await search.getByRole('button',{name:/Game All dark/}).click();
    await search.locator('.lamps button').first().click();
    assert.match(await search.locator('.game-controls output').textContent(),/1 move/);
    console.log('PASS: offline peer exchange, local copy and searchable game');
    const hardware=section('hardware');
    const rail=hardware.locator('.pull input');
    await rail.evaluate(el=>el.scrollIntoView({behavior:'instant',block:'center'}));
    const separation=()=>rail.evaluate(el=>el.valueAsNumber);
    const open=await separation();
    const poses=()=>hardware.locator('.assembly [data-part]').evaluateAll(parts=>
      Object.fromEntries(parts.map(el=>[el.dataset.part,el.getAttribute('transform')])));
    const framing=()=>hardware.locator('.drawing').getAttribute('viewBox');
    const fullFrame=await framing();
    const first=await poses();
    await page.waitForFunction(before=>{
      const root=document.querySelector('[data-key=hardware]').shadowRoot;
      return ['bolts','cap','sled','host'].every(name=>
        root.querySelector(`[data-part="${name}"]`).getAttribute('transform')!==before[name]);
    },first);
    assert.equal(await framing(),fullFrame,'idle floating must not change zoom or centring');
    await page.emulateMedia({reducedMotion:'reduce'});
    await page.waitForFunction(()=>!document.querySelector('[data-key=hardware]').shadowRoot.querySelector('.plate').style.transform);
    const frames=await hardware.locator('.drawing').evaluate(async svg=>{
      const slider=svg.closest('.exploded').querySelector('input'),samples=[];
      for(const value of [0,19,41,100,162,188]){
        slider.value=value;slider.dispatchEvent(new Event('input'));
        // Measure after the browser commits the SVG transforms and viewBox together.
        await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
        const box=svg.getBoundingClientRect();
        const points=[...svg.querySelectorAll('[data-part] .contour')].flatMap(path=>{
          const ctm=path.getScreenCTM(),length=path.getTotalLength();
          return Array.from({length:501},(_,i)=>path.getPointAtLength(i*length/500).matrixTransform(ctm));
        });
        const xs=points.map(p=>p.x),ys=points.map(p=>p.y);
        samples.push({zoom:box.width/svg.viewBox.baseVal.width,
          left:(Math.min(...xs)-box.left)/box.width,right:(box.right-Math.max(...xs))/box.width,
          top:(Math.min(...ys)-box.top)/box.height,bottom:(box.bottom-Math.max(...ys))/box.height});
      }
      return samples;
    });
    for(const [i,{zoom,left,right,top,bottom}] of frames.entries()){
      assert.ok(Math.abs(left-right)<.01 && Math.abs(top-bottom)<.01);
      assert.ok(Math.abs(Math.min(left,right,top,bottom)-.06)<.01);
      if(i)assert.ok(zoom<=frames[i-1].zoom);
    }
    assert.ok(frames[0].zoom>1.5*frames.at(-1).zoom);
    const still=await poses();
    await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
    assert.deepEqual(await poses(),still);
    await page.emulateMedia({reducedMotion:'no-preference'});
    await rail.hover();
    await page.mouse.wheel(-50,0);
    await page.waitForFunction(max=>document.querySelector('[data-key=hardware]').shadowRoot.querySelector('.pull input').valueAsNumber<max,open);
    await rail.press('Home');
    assert.equal(await separation(),0);
    const box=await rail.boundingBox();
    const right=box.x+box.width-23,y=box.y+box.height/2;
    await page.mouse.move(right,y);
    await page.mouse.down();
    await page.mouse.move(right-70,y,{steps:3});
    const released=await separation();
    await page.mouse.up();
    assert.ok(released>0&&released<open);
    await page.waitForFunction(value=>document.querySelector('[data-key=hardware]').shadowRoot.querySelector('.pull input').valueAsNumber>value,released);
    await rail.press('Home');
    assert.equal(await separation(),0);
    const closed=await poses();
    for(const part of ['bolts','cap','host'])assert.equal(closed[part],closed.sled);
    console.log('PASS: independent float, reduced motion, reassembly, horizontal wheel, flick inertia and keyboard interruption');
    const device=section('device');
    await device.scrollIntoViewIfNeeded();
    await device.locator('.runtime[data-status=ready]').waitFor({timeout:60000});
    await device.frameLocator('iframe').locator('#app #collections').waitFor({state:'attached'});
    const builder=section('configure');
    await builder.locator('.part').last().click();
    await builder.locator('.part').first().click();
    assert.match(await builder.locator('.bench').getAttribute('href'),/stack=head,battery,battery,usb/);
    const ids=await builder.locator('.layer.in').evaluateAll(layers=>layers.map(l=>l.dataset.cad));
    assert.deepEqual(ids,['sled','sled','usb']);
    await builder.locator('.layer[data-cad=usb]').press('Enter');
    assert.equal(await builder.locator('.layer.in').count(),2);
    await builder.locator('.part').last().dragTo(builder.locator('.stage'));
    assert.equal(await builder.locator('.layer.in').count(),3);
    const build=await builder.locator('.bench').getAttribute('href');
    const shop=await browser.newPage();
    await shop.goto(new URL(build,page.url()).href);
    await shop.waitForSelector('.viewport canvas',{timeout:45000});
    assert.equal(await shop.locator('[data-sku=battery] output').innerText(),'2');
    assert.equal(await shop.locator('[data-sku=usb] output').innerText(),'1');
    await shop.locator('.checkout').click();
    const email=new URL(await shop.locator('dialog a[href^="mailto:"]').getAttribute('href'));
    assert.match(email.searchParams.get('body'),/Battery sled × 2/);
    assert.match(email.searchParams.get('body'),/USB-C circuit × 1/);
    await shop.close();
    for(const width of [1280,700,681,680,390,320]){
      await page.setViewportSize({width,height:840});
      await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
      assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),`page overflows at ${width}`);
    }
    assert.deepEqual(errors,[]);
    console.log('PASS: native firmware interface, two sleds + USB, responsive widths');
    await page.close();
    const mobile=await browser.newPage({viewport:{width:320,height:740},hasTouch:true,reducedMotion:'reduce'});
    await mobile.addInitScript(()=>{
      const original=HTMLCanvasElement.prototype.getContext;
      HTMLCanvasElement.prototype.getContext=function(type,...args){
        return type.startsWith('webgl')?null:original.call(this,type,...args);
      };
    });
    await mobile.goto(`${base}/?colour=Original`);
    const drawing=mobile.locator('[data-key=hero] .machine[data-unavailable] .cad-device');
    await drawing.waitFor();
    assert.equal(await drawing.locator('canvas').evaluate(c=>c.toDataURL()),pixels);
    assert.ok(Math.abs(await drawing.evaluate(el=>el.parentElement.clientHeight/innerHeight)-.57)<.005);
    assert.ok(await mobile.locator('.stream .slot').first().evaluate(async el=>{
      const before=el.style.transform;
      await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
      return before!==''&&before===el.style.transform;
    }));
    const network=mobile.locator('[data-key=paths]');
    for(const id of [1,2,3,4]){
      await network.locator(`[data-node="${id}"]`).tap();
      assert.equal(await network.locator('.moving').count(),0);
      assert.equal(await network.locator('[data-role=main]').getAttribute('data-node'),String(id));
    }
    const toggle=mobile.locator('.finish-toggle'),palette=mobile.locator('.product-nav .samples');
    assert.ok(await palette.isHidden());
    assert.ok(await mobile.locator('.product-nav').evaluate(el=>el.scrollWidth<=innerWidth&&el.offsetHeight<=56));
    await toggle.press('Enter');
    await palette.waitFor();
    await mobile.keyboard.press('Escape');
    await palette.waitFor({state:'hidden'});
    await toggle.tap();
    await mobile.touchscreen.tap(10,160);
    await palette.waitFor({state:'hidden'});
    await toggle.tap();
    await palette.locator('[title=Marine]').tap();
    await palette.waitFor({state:'hidden'});
    assert.match(await toggle.getAttribute('aria-label'),/Marine/);
    assert.match(await network.locator('[data-role=main] .identity').textContent(),/05 · Marine/);
    assert.equal(await drawing.evaluate(el=>getComputedStyle(el).getPropertyValue('--shell').trim()),'#1956bf');
    await toggle.tap();
    await mobile.setViewportSize({width:768,height:740});
    await toggle.waitFor({state:'hidden'});
    await palette.locator('[title=Marine][aria-pressed=true]').waitFor();
    await mobile.setViewportSize({width:320,height:740});
    await toggle.waitFor();
    assert.ok(await palette.isHidden());
    await network.locator('[data-hop="0"]').tap();
    assert.equal(await network.locator('[data-role=main]').getAttribute('data-node'),'0');
    console.log('PASS: responsive finish popover, touch navigation, reduced motion, repaint and non-WebGL hero');
  }finally{await browser.close();}
})().catch(error=>{console.error(error);process.exitCode=1;});
