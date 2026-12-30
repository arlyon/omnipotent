const assert = require('node:assert/strict');
const {chromium} = require(process.env.PLAYWRIGHT_PATH || 'playwright');
const base = process.env.SITE_URL || 'http://127.0.0.1:8000';

(async()=>{
  const browser=await chromium.launch({chromiumSandbox:true,executablePath:process.env.CHROMIUM_PATH});
  try {
    const page=await browser.newPage({viewport:{width:1280,height:850}});
    const errors=[];
    page.on('pageerror',e=>errors.push(e.message));
    page.on('console',msg=>{if(msg.type()==='error'&&msg.text().includes('Shader'))errors.push(msg.text());});
    await page.goto(base);
    const section=page.locator('#companion'),canvas=section.locator('canvas');
    assert.equal(await page.locator('[data-key=hardware] + #companion + [data-key=device]').count(),1);
    await page.locator('[data-key=hero] .machine[data-seated][aria-label*="companion button"]').waitFor();
    // The same cap must sit on the shell's machined X plane at every viewing
    // angle, even as the cord is simulated in world rather than device axes.
    const placement=await page.evaluate(async()=>{
      const {dock}=await import('/studies/sections/companion/dock.mjs');
      const {Group,Vector3}=await import('three');
      const device=new Group(),attachment=await dock();
      device.add(attachment.root);
      const cap=attachment.root.getObjectByName('Cap');
      const contact=new Vector3(0,0,cap.geometry.boundingBox.min.z);
      return [0,.5,1.8,-2.4].map((yaw,i)=>{
        device.rotation.set(.32,yaw,.1);
        attachment.update(i*16,false);
        const p=device.worldToLocal(cap.localToWorld(contact.clone()));
        return p.toArray().map(v=>Math.round(v*1e6));
      });
    });
    for(const [x,y,z] of placement){
      assert.equal(x,38950);assert.equal(y,73000);assert.ok(Math.abs(z)<1);
    }
    await section.scrollIntoViewIfNeeded();
    await canvas.waitFor();
    assert.ok(await section.locator('img').isHidden());
    // Exercise the actual solver under reversals, then let the loop settle.
    const result=await page.evaluate(async()=>{
      const {rope}=await import('/studies/sections/companion/rope.mjs');
      const {Quaternion,Vector3}=await import('three');
      const line=rope(),q=new Quaternion(),axis=new Vector3(1,2,3).normalize();
      line.reset(q);
      let pinned=true,finite=true,moving=false,maxStretch=0;
      for(let i=0;i<1200;i++){
        q.setFromAxisAngle(axis,i<240?Math.sin(i/24)*3:0);
        moving=line.step(q);
        pinned &&= line.nodes[0].equals(new Vector3(0,29,10.65).applyQuaternion(q)) && line.nodes.at(-1).equals(line.nodes[0]);
        const length=line.lengths.reduce((sum,_,j)=>sum+line.nodes[j].distanceTo(line.nodes[j+1]),0);
        maxStretch=Math.max(maxStretch,length/line.total-1);
        finite &&= line.nodes.every(p=>Number.isFinite(p.length()) && p.length()<100);
      }
      const bight=line.nodes[(line.nodes.length-1)/2];
      return {pinned,finite,moving,down:bight.y<0,maxStretch};
    });
    const {maxStretch,...state}=result;
    assert.ok(maxStretch<.02,`peak loop elongation ${maxStretch}`);
    assert.deepEqual(state,{pinned:true,finite:true,moving:false,down:true});
    console.log(`Peak loop elongation: ${(100*maxStretch).toFixed(2)}%`);
    await canvas.scrollIntoViewIfNeeded();
    const before=await canvas.screenshot();
    const box=await canvas.boundingBox();
    await page.mouse.move(box.x+box.width/2,box.y+120);
    await page.mouse.down();
    await page.mouse.move(box.x+box.width/2+145,box.y+160,{steps:6});
    await page.mouse.up();
    const flick=await canvas.screenshot();
    assert.ok(!before.equals(flick));
    // Two screenshots can land on the same composited frame under software WebGL.
    let swinging=false;
    for(let i=0;i<6&&!swinging;i++){
      await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
      swinging=!flick.equals(await canvas.screenshot());
    }
    assert.ok(swinging,'cord should keep moving after release');
    await page.emulateMedia({reducedMotion:'reduce'});
    await canvas.press('Home');
    const still=await canvas.screenshot();
    await canvas.press('ArrowRight');
    const rotated=await canvas.screenshot();
    assert.ok(!still.equals(rotated));
    assert.ok(rotated.equals(await canvas.screenshot()));
    await canvas.press('Home');
    assert.ok(still.equals(await canvas.screenshot()));
    await canvas.press('+');
    await section.getByRole('button',{name:'Fit view'}).waitFor();
    assert.ok(!still.equals(await canvas.screenshot()));
    await canvas.press('-');
    await section.getByRole('button',{name:'Zoom in'}).waitFor();
    assert.ok(still.equals(await canvas.screenshot()));
    const finish=name=>page.locator(`.product-nav .samples [title="${name}"]`).click();
    // Inspect coloured pixels rather than the background, which also changes.
    const bluePixels=async()=>page.evaluate(async data=>{
      const img=new Image();img.src='data:image/png;base64,'+data;await img.decode();
      const c=document.createElement('canvas');c.width=img.width;c.height=img.height;
      const ctx=c.getContext('2d');ctx.drawImage(img,0,0);
      const rgba=ctx.getImageData(0,0,c.width,c.height).data;
      let hub=0,cord=0;
      for(let i=0;i<rgba.length;i+=4){
        if(rgba[i+2]-rgba[i]>50){if(i<rgba.length*.4)hub++;else cord++;}
      }
      return {hub,cord};
    },(await canvas.screenshot()).toString('base64'));
    assert.deepEqual(await bluePixels(),{hub:0,cord:0});
    await finish('Marine');
    const marine=await bluePixels();
    assert.ok(marine.hub>500 && marine.cord>100,'the resting hub and cord must follow the global finish');
    await page.emulateMedia({reducedMotion:'no-preference'});
    await finish('Expedition');
    await finish('Marine');
    await page.waitForFunction(()=>document.documentElement.style.getPropertyValue('--shell')==='#1956bf');
    const returned=await bluePixels();
    assert.ok(returned.hub>500 && returned.cord>100,'interrupted transition returns to Marine');
    assert.deepEqual(errors,[]);
    const touch=await browser.newPage({viewport:{width:390,height:840},hasTouch:true,isMobile:true});
    await touch.goto(base+'/#companion');
    const surface=touch.locator('#companion canvas');
    await surface.tap();
    assert.ok(await surface.evaluate(c=>getComputedStyle(c).touchAction.includes('pan-y') && document.documentElement.scrollWidth<=innerWidth));
    const client=await touch.context().newCDPSession(touch);
    const bounds=await surface.boundingBox();
    for(const gap of [30,45,60,75]){
      await client.send('Input.dispatchTouchEvent',{
        type:gap===30?'touchStart':'touchMove',
        touchPoints:[-1,1].map((sign,id)=>({id,x:195+sign*gap,y:bounds.y+bounds.height/2}))
      });
    }
    await client.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
    await touch.locator('#companion').getByRole('button',{name:'Fit view'}).click();
    const start=await touch.evaluate(()=>scrollY);
    for(let i=0;i<=8;i++){
      await client.send('Input.dispatchTouchEvent',{
        type:i===0?'touchStart':i===8?'touchEnd':'touchMove',
        touchPoints:i===8?[]:[{x:200,y:650-i*24}]
      });
    }
    await touch.waitForFunction(y=>scrollY>y+50,start);
    await touch.route('**/button.glb',route=>route.abort());
    const fallback=touch.waitForEvent('console',msg=>msg.text().includes('Showing companion poster'));
    await touch.reload();
    await fallback;
    await touch.locator('#companion img').evaluate(img=>img.decode());
    assert.ok(await touch.locator('#companion img').isVisible());
    console.log('PASS: loop constraints, inertia, finish transitions, keyboard, reduced motion, pinch, scroll and poster');
  } finally {await browser.close();}
})().catch(error=>{console.error(error);process.exitCode=1;});
