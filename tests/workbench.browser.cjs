const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_PATH || 'playwright');
const base = process.env.SITE_URL || 'http://127.0.0.1:8000';

(async () => {
  const browser = await chromium.launch({headless:true, chromiumSandbox:true,
    ...(process.env.CHROMIUM_PATH ? {executablePath:process.env.CHROMIUM_PATH} : {})});
  try {
    for (const mobile of [false, true]) {
      const page = await browser.newPage({ viewport:mobile ? {width:375,height:812} : {width:1280,height:820},
        hasTouch:mobile, reducedMotion:mobile ? 'reduce' : 'no-preference' });
      page.setDefaultTimeout(8000);
      const errors = [];
      page.on('pageerror', error => errors.push(error.message));
      page.on('console', message => {
        if (message.type() === 'error' && /shader|WebGLProgram/i.test(message.text())) errors.push(message.text());
      });
      await page.goto(`${base}/build/device/`);
      // Cold WebGL shader compilation and the first device mount can outlast
      // the shorter interaction timeout on software-rendered Chromium.
      await page.waitForSelector('#scene canvas',{timeout:30000});
      await page.waitForSelector('#power-state[data-state=online]',{timeout:30000});
      const click = selector => page.locator(selector).click();
      const mode = async name => {
        if(name==='build')return click('.back');
        await click(name==='inspect'?'#inspect-hardware':'#edit-display');
      };
      const select = name => click(`[data-id=${name}]`);
      const operate = async name => { await select(name); await click('#toggle'); };
      const pixels = () => page.locator('#framebuffer canvas').evaluate(c => c.toDataURL());
      const fits = async () => assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
      assert.equal(await page.locator('header [data-mode]').count(),0);
      await click('[data-colour=Camo]');
      const review=page.getByRole('button',{name:'Review build'});
      await review.click();
      const dialog=page.locator('dialog.review');
      assert.match(await dialog.innerText(),/Camo · Computer \+ Battery sled/);
      const mail=new URL(await dialog.locator('a').getAttribute('href'));
      assert.equal(mail.protocol,'mailto:');
      assert.equal(mail.pathname,'alex@arlyon.dev');
      assert.match(mail.searchParams.get('body'),/build\/device\/#colour=Camo&stack=head%2Cbattery/);
      await dialog.getByText('Edit build').click();
      assert.equal(await page.locator('aside details').count(),0);
      assert.match(await page.locator('aside h2').evaluate(el=>getComputedStyle(el).fontFamily),/Schibsted Grotesk/);
      await page.evaluate(()=>{
        window.drawerMotion=[];
        document.addEventListener('animationstart',e=>{
          if(e.target.matches('.drawer'))window.drawerMotion.push(e.target.dataset.state);
        });
      });
      await click('#try-device');
      const drawer=page.getByRole('dialog',{name:'Try Omnipotent live'});
      await drawer.locator('#app').waitFor();
      assert.equal(await drawer.getAttribute('data-vaul-drawer-direction'),mobile?'bottom':'right');
      assert.match(await drawer.innerText(),/connect to Omnipotent over Wi-Fi/);
      assert.equal(await drawer.locator('.media-choice').count(),0);
      await page.keyboard.press('Escape');
      await page.locator('.drawer').waitFor({state:'detached'});
      assert.deepEqual(await page.evaluate(()=>window.drawerMotion),mobile?[]:['open','closed']);
      await page.waitForSelector('#try-device:focus');
      assert.equal(await page.getAttribute('[data-colour=Camo]','aria-pressed'),'true');
      await mode('inspect');
      assert.equal(await page.locator('#parts button').count(), 19);
      await page.evaluate(async()=>{
        const {OrthographicCamera,Group,Vector3}=await import('three');
        const cameraUpdate=OrthographicCamera.prototype.updateMatrixWorld;
        OrthographicCamera.prototype.updateMatrixWorld=function(...args){
          if(this.position.z===1) window.benchCamera=this;
          return cameraUpdate.apply(this,args);
        };
        const groupUpdate=Group.prototype.updateMatrixWorld;
        Group.prototype.updateMatrixWorld=function(...args){
          if(this.name==='cap') window.tray=this.parent;
          return groupUpdate.apply(this,args);
        };
        window.hitPoint=name=>{
          const mesh=window.tray.getObjectByName(name);
          const p=mesh.getWorldPosition(new Vector3()).project(window.benchCamera);
          const el=document.querySelector('#scene canvas');
          return {x:(1+p.x)*el.clientWidth/2,y:(1-p.y)*el.clientHeight/2};
        };
      });
      assert.equal(await page.locator('#parts').getByText(/screw|power button/i).count(),0);
      assert.equal(await page.locator('#travel').count(),0);
      await fits();
      const yawAt=angle=>page.waitForFunction(target=>window.tray && Math.abs(window.tray.parent.rotation.y-target)<.002,angle,{timeout:30000});
      await page.locator('#scene').press('ArrowLeft',{timeout:30000});
      await yawAt(-.68);
      await page.locator('#scene').press('Home',{timeout:30000});
      await yawAt(-.48);
      await click('#inside');
      assert.equal(await page.locator('#inside').getAttribute('aria-pressed'), 'true');
      await click('#inside');
      await mode('scenarios');
      await fits();
      const ready=await pixels();
      await page.waitForFunction(()=>window.tray && window.benchCamera);
      const ink = await page.evaluate(async()=>{
        const texture=window.tray.getObjectByName('epaper_surface').material.map.image;
        const raw=document.querySelector('#framebuffer canvas');
        const before=raw.toDataURL();
        document.querySelector('#redraw').click();
        const flash=texture.toDataURL()!==before;
        const native=raw.toDataURL()===before;
        return [flash,native];
      });
      assert.deepEqual(ink,[!mobile,true]);
      // A slow WebGL frame may delay the second timer in a full refresh.
      await page.waitForFunction(before=>window.tray.getObjectByName('epaper_surface').material.map.image.toDataURL()===before,ready);
      const partial=await page.evaluate(async()=>{
        const {createEpaperSurface}=await import('./js/epaper.mjs');
        const {inkRefresh}=await import('./js/ink-refresh.mjs');
        const target=createEpaperSurface({state:'sleep'});
        const screen=inkRefresh(target,{value:'partial'},()=>{});
        const read=c=>c.getContext('2d').getImageData(0,0,c.width,c.height).data;
        const before=read(screen.canvas);
        let dirty;
        target.subscribe((_,regions)=>{dirty=regions;});
        const {screenStates}=await import('./js/state.mjs');
        target.setContent({...screenStates.sleep,battery:86});
        const during=read(screen.canvas), final=read(target.canvas);
        let changed=0, intermediate=0, outside=0;
        for(let i=0;i<before.length;i+=4){
          const x=(i/4)%296, y=Math.floor(i/4/296);
          if(before[i]!==during[i]) {
            changed++;
            if(during[i]!==final[i]) intermediate++;
            if(!dirty.some(([a,b,w,h])=>x>=a && x<a+w && y>=b && y<b+h)) outside++;
          }
        }
        await new Promise(resolve=>setTimeout(resolve,180));
        const equal=screen.canvas.toDataURL()===target.canvas.toDataURL();
        target.dispose();return [changed>0,intermediate>0,outside,equal];
      });
      assert.deepEqual(partial,[true,!mobile,0,true]);
      await page.getByRole('button',{name:'Message',exact:true}).click();
      await page.fill('#field-title','INCOMING');
      await page.fill('#scenario-name','Overnight');
      await click('#save');
      await click('#new');
      await page.selectOption('#saved','Overnight');
      assert.equal(await page.inputValue('#field-title'),'INCOMING');
      await click('#step'); await click('#restart');
      const message=await pixels();
      assert.notEqual(ready,message);
      await page.setInputFiles('#import',{name:'bad.json',mimeType:'application/json',buffer:Buffer.from('{')});
      await page.getByText(/Invalid scenario/).waitFor();
      assert.equal(await pixels(),message);
      await mode('inspect');
      await operate('sled');
      assert.match(await page.textContent('#message'),/Bottom cap first/);
      await operate('cap');
      await page.waitForSelector('[data-id=cap][data-out=true]');
      await review.click();
      assert.equal(await dialog.locator('a').getAttribute('href'),mail.href);
      await dialog.getByText('Edit build').click();
      await click('#undo');
      assert.ok(await page.isDisabled('#undo'));
      await click('#redo');
      // Observe the actual rendered groups without exposing a testing API in the app.
      await page.evaluate(async () => {
        const {Group} = await import('three');
        const update=Group.prototype.updateMatrixWorld;
        window.stackSamples=[];
        Group.prototype.updateMatrixWorld=function(...args) {
          if (this.name==='sled') {
            const board=this.parent.children.find(g=>g.name==='board');
            window.stackSamples.push([this.position.x,this.position.y,this.position.distanceTo(board.position)]);
          }
          return update.apply(this,args);
        };
      });
      await page.waitForTimeout(mobile?150:1100);
      const stage=page.locator('#scene canvas');
      assert.deepEqual(await stage.boundingBox(),await page.locator('.stage').boundingBox());
      await stage[mobile?'tap':'click']({position:await page.evaluate(()=>window.hitPoint('cradle'))});
      await page.waitForSelector('[data-id=sled][data-out=true]');
      await page.waitForFunction(()=>window.stackSamples.some(([x,y])=>x<-.104 && Math.abs(y)<.001));
      assert.ok(await page.evaluate(()=>window.stackSamples.every(([, ,gap])=>gap<1e-8)));
      await operate('lora');
      assert.match(await page.textContent('#message'), /Radio clips first/);
      await operate('radioClips');
      await operate('lora');
      await page.waitForSelector('[data-id=lora][data-out=true]');
      await operate('lora');
      await operate('radioClips');
      await operate('cover');
      await page.waitForSelector('[data-id=cover][data-out=true]');
      await click('#undo');
      await page.waitForSelector('[data-id=cover][data-out=false]');
      await page.waitForSelector('[data-id=sled][data-out=true]');
      await operate('contacts');
      assert.match(await page.textContent('#message'),/Mainboard first/);
      await operate('board');
      await page.waitForFunction(()=>window.stackSamples.some(([, ,gap])=>gap>.05));
      await operate('screen');
      await mode('scenarios');
      assert.ok(await page.isDisabled('#play'));
      assert.equal(await pixels(),message);
      await mode('inspect');
      await click('#restore');
      await page.waitForFunction(()=>document.querySelector('#framebuffer canvas').ariaLabel.includes('LIBRARY READY'));
      assert.notEqual(await pixels(),message);
      await click('#undo'); assert.ok(await page.isDisabled('#play'));
      await click('#redo'); assert.ok(await page.isEnabled('#play'));
      // This round trip deliberately reconnects the panel, after the ink test.
      await operate('cap');await operate('sled');
      await operate('sdCard');
      assert.match(await page.textContent('#message'), /Open J4/);
      await operate('sdLid');await operate('sdCard');await operate('sdLid');
      assert.match(await page.textContent('#message'), /reader empty/);
      await click('#restore');
      await page.waitForSelector('[data-id=sdCard][data-out=true]');
      await page.waitForSelector('[data-id=sled][data-out=false]');
      await operate('sdCard');
      assert.match(await page.textContent('#message'), /Open J4/);
      await operate('cap');await operate('sled');await operate('sdLid');
      await operate('sdCard');await operate('sdLid');
      await page.waitForSelector('[data-id=sdCard][data-out=false]');
      await page.waitForSelector('[data-id=sdLid][data-out=false]');
      await click('#restore');
      await select('cell2'); await click('#isolate'); await click('#plus'); await click('#clear');
      await mode('build');
      await page.locator('[data-stack=usb]').dragTo(page.locator('#scene canvas'));
      await page.waitForSelector('[data-stack=usb][aria-pressed=true]');
      assert.ok(await page.isHidden('#housing'));
      await click('[data-stack=battery]');
      assert.equal(await page.locator('[data-layer=battery]').count(),2);
      await click('[data-layer=head]');
      assert.match(await page.textContent('#stack-info'),/without the computer/);
      await click('[data-stack=head]');await click('[data-layer=usb]');
      await page.locator('[data-layer=battery]').last().click(); await click('#housing');
      assert.match(await page.textContent('#stack-info'),/enclosed/);
      await mode('inspect');
      for (const id of ['host','power','radio','driver','processor']) {
        await select(id);
        await page.waitForSelector(`[data-id=${id}][aria-pressed=true]`);
      }
      await click('#clear'); await click('[data-colour=Marine]'); await click('[data-light=night]');
      await click('[data-view=base]');
      await page.waitForTimeout(mobile?120:800);
      // Pick the actual head of the left-hand cap screw, not the list control.
      const canvas=page.locator('#scene canvas');
      await canvas[mobile?'tap':'click']({position:await page.evaluate(()=>window.hitPoint('screw1'))});
      await page.waitForSelector('[data-id=cap][data-out=true]');
      await operate('cap');
      await page.waitForSelector('[data-id=cap][data-out=false]');
      assert.deepEqual(errors, []);
      await page.close();
    }
    const noScreen = await browser.newPage();
    await noScreen.route('**/display.wasm', route => route.abort());
    await noScreen.goto(`${base}/build/device/`);
    await noScreen.waitForSelector('#scene canvas');
    await noScreen.getByText(/Display unavailable/).first().waitFor();
    await noScreen.close();
    const fallback = await browser.newPage();
    await fallback.route('**/assembly.glb', route => route.abort());
    await fallback.goto(`${base}/build/device/`);
    await fallback.getByText(/3D unavailable/).waitFor();
    assert.ok(await fallback.locator('#preview').isVisible());
    console.log('PASS: workbench, retained WASM pixels, scenarios, assembly, stack, board studies, touch and fallback');
  } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
