import * as THREE from 'three';
import { loadAssembly, loadBoards, cartridge, head, battery } from './assembly.mjs';
import { inkRefresh } from './ink-refresh.mjs';
import { components, boards as boardInfo } from './bench-state.mjs';
import { epaperMaterial } from './epaper-material.mjs';
import { lightStudio } from './studio.mjs';

const reduced = matchMedia('(prefers-reduced-motion: reduce)');
const origin = new THREE.Vector3();
const millimetres = xyz => new THREE.Vector3(...xyz).multiplyScalar(.001);
const fronts = {front:[0,0], back:[Math.PI,0], base:[0,-Math.PI/2], top:[0,Math.PI/2], hero:[-.48,.27], dock:[-.48,-.45]};

export async function benchView(host, display, onPick, onFailure, onRemove) {
  const renderer = new THREE.WebGLRenderer({alpha:true, antialias:true});
  const canvas = renderer.domElement;
  renderer.setPixelRatio(Math.min(devicePixelRatio,2));
  const scene = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(-1,1,1,-1,.001,3);
  camera.position.z = 1;
  const pivot = new THREE.Group(), tray = new THREE.Group();
  scene.add(pivot); pivot.add(tray);
  const model = await loadAssembly();
  const environment = lightStudio(renderer,scene);
  const lights = scene.children.filter(o => o.isLight).map(o => [o,o.intensity]);
  // The studio key is fixed while the assembly rotates inside the shadow frustum.
  const key = lights.find(([lamp]) => lamp.isDirectionalLight)[0];
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFSoftShadowMap;
  key.castShadow = true;
  key.shadow.mapSize.set(1024,1024);
  key.shadow.normalBias = .00018;
  key.shadow.bias = -.0002;
  key.shadow.camera.near = key.position.length()-.4;
  key.shadow.camera.far = key.position.length()+.4;
  const groups = new Map();
  function mount(root) {
    for (const mesh of [...root.children]) {
      const id = mesh.userData.part;
      if (!groups.has(id)) {
        const group = new THREE.Group(); group.name = id;
        groups.set(id, group); tray.add(group);
      }
      const group = groups.get(id);
      mesh.material = mesh.material.clone();
      mesh.castShadow = mesh.receiveShadow = true;
      mesh.geometry.computeBoundingBox();
      // Use each fastener's actual axis for rotation, not the assembly origin.
      if (mesh.name.startsWith('screw') || mesh.name.startsWith('panelBolt')) {
        mesh.geometry.boundingBox.getCenter(mesh.position);
        mesh.geometry.center();
        mesh.userData.seated = mesh.position.clone();
      }
      group.add(mesh);
    }
  }
  mount(model);
  const second = new THREE.Group();
  for (const id of battery) for (const mesh of groups.get(id).children) second.add(mesh.clone());
  tray.add(second); second.position.y=-.08;
  const panel = tray.getObjectByName('epaper_surface');
  let ink;
  if (display) {
    ink = inkRefresh(display,document.getElementById('waveform'),()=>{panel.material.map.needsUpdate=true;invalidate();});
    panel.material = epaperMaterial(ink.canvas,renderer);
    document.getElementById('redraw').onclick=ink.flash;
  }
  const shell = groups.get('shell').children.find(mesh => mesh.userData.finish==='shell');
  const paint = shell.material.map;
  let recolour;
  function palette(primary,secondary) {
    const sheet = document.createElement('canvas');
    sheet.width = paint.image.width; sheet.height = paint.image.height;
    const ctx = sheet.getContext('2d'); ctx.drawImage(paint.image,0,0);
    const pixels = ctx.getImageData(0,0,sheet.width,sheet.height);
    const a = new THREE.Color(primary), b = new THREE.Color(secondary);
    const from = a.clone().convertLinearToSRGB().toArray(), to = b.clone().convertLinearToSRGB().toArray();
    for (let i=0;i<pixels.data.length;i+=4) {
      const t = THREE.MathUtils.clamp((pixels.data[i+1]-57)/179,0,1);
      for (let j=0;j<3;j++) pixels.data[i+j]=255*(from[j]+t*(to[j]-from[j]));
    }
    ctx.putImageData(pixels,0,0);
    recolour?.dispose();
    recolour = new THREE.CanvasTexture(sheet); recolour.flipY=false; recolour.channel=1;
    recolour.colorSpace = THREE.SRGBColorSpace;
    shell.material.map = recolour;
    tray.traverse(mesh => {
      if (mesh.userData.finish==='red') mesh.material.color.copy(a);
      if (mesh.userData.finish==='white') mesh.material.color.copy(b);
    });
    invalidate();
  }
  function lighting(mode) {
    scene.environmentIntensity = {studio:1,day:1.18,night:.64}[mode];
    for (const [lamp,base] of lights) lamp.intensity = base*({studio:1,day:1.1,night:.38}[mode]);
    invalidate();
  }
  let loading;
  async function boards() {
    if (!loading) loading = loadBoards().then(mount).catch(error => { loading=null; throw error; });
    await loading;
  }
  let yaw = -.48, pitch=.27, zoom=1, targetYaw=yaw, targetPitch=pitch;
  let frame, drag, last=0, span=0, action, selected=null, inspectOnly=null, stack=null;
  let removed=new Set(), hideShell=false, reading=false;
  const size = new THREE.Vector3(), centre = new THREE.Vector3();
  const bounds = new THREE.Box3(), partBox = new THREE.Box3();
  const ray = new THREE.Raycaster();
  const transform = new THREE.Matrix4(), local = new THREE.Matrix4();
  const stamp=host.parentElement.querySelector('.stamp'), footer=host.parentElement.querySelector('.foot');
  function include(mesh,group) {
    group.updateMatrix();mesh.updateMatrix();
    local.multiplyMatrices(group.matrix,mesh.matrix);
    transform.multiplyMatrices(pivot.matrix,local);
    bounds.union(partBox.copy(mesh.geometry.boundingBox).applyMatrix4(transform));
  }
  function invalidate() {
    if (!frame) {
      if (!last && span) last=performance.now();
      frame=requestAnimationFrame(draw);
    }
  }
  function pose(name) {
    const [x,y] = fronts[name];
    targetYaw = yaw + Math.atan2(Math.sin(x-yaw),Math.cos(x-yaw));
    targetPitch=y; zoom=1; invalidate();
  }
  function update(next, move) {
    if (move==='sled' || move===null) ink?.settle();
    removed=next.removed; selected=next.selected; inspectOnly=next.isolated;
    hideShell=next.hideShell; stack=next.stack; reading=next.reading;
    action = move && !reduced.matches ? {id:move, start:performance.now()} : null;
    zoom=1; invalidate();
  }
  function offset(id, t) {
    if (action?.id !== id) return removed.has(id) ? millimetres(components[id][3]) : origin;
    let amount = removed.has(id) ? t : 1-t;
    if (id==='cap' || id==='cover') amount = Math.max(0, (amount-.3)/.7);
    if (id==='sled') amount = Math.max(0,(amount-.18)/.82);
    if (id==='antenna') {
      const lift=6*25.4/36;
      if (amount<.6) return millimetres([0,lift*amount/.6,0]);
      if (amount<.75) return millimetres([0,lift+(17-lift)*(amount-.6)/.15,0]);
      return millimetres([0,17,0]).lerp(millimetres(components[id][3]),(amount-.75)*4);
    }
    const [, , exit, park] = components[id];
    const path = millimetres(exit);
    if (amount < .45) return path.multiplyScalar(amount/.45);
    // Park clear of the extraction axis before returning to bench height.
    if (id==='sled') {
      path.x=park[0]*.001*Math.min(1,(amount-.45)/.3);
      return path.lerp(millimetres(park),Math.max(0,(amount-.75)/.25));
    }
    return path.lerp(millimetres(park),(amount-.45)/.55);
  }
  function draw(now) {
    frame=0;
    const w=host.clientWidth,h=host.clientHeight;
    if (!w || !h) return;
    // Damping is time-based, including slow frames on software WebGL.
    const mix = reduced.matches || !last ? 1 : 1-Math.exp(-Math.max(0,now-last)/70);
    last=now;
    yaw+=(targetYaw-yaw)*mix; pitch+=(targetPitch-pitch)*mix;
    pivot.rotation.set(pitch,yaw,0);pivot.updateMatrix();
    const t=action ? THREE.MathUtils.smoothstep(now-action.start,0,action.id==='antenna'?1200:640) : 1;
    const slide=offset('sled',t);
    bounds.makeEmpty();
    second.visible=stack?.count===2;
    second.position.set(0,-.08,0);
    if (second.visible) for (const mesh of second.children) include(mesh,second);
    for (const [id,g] of groups) {
      const installed = Boolean(components[id]);
      g.visible=inspectOnly ? id===inspectOnly : installed;
      if (inspectOnly==='sled') g.visible=cartridge.includes(id) && (id==='sled' || !removed.has(id));
      if (stack) g.visible = (stack.head && head.includes(id)) || (stack.dock && id==='power') ||
        (stack.count>0 && battery.includes(id)) || (stack.closed && installed);
      if (stack && id==='sdCard' && removed.has(id)) g.visible=false;
      if (reading) g.visible=id==='screen';
      if (hideShell && !inspectOnly && ['shell','screen'].includes(id)) g.visible=false;
      if (!g.visible) continue;
      g.position.copy(origin);
      // Board studies are in KiCad STEP axes; the installed rail study uses drawing Y.
      g.scale.z = stack?.dock && id==='power' ? -1 : 1;
      if (stack?.dock && id==='power') g.position.y=.081-.0045795-.08*stack.count;
      if (!stack && !inspectOnly) {
        if (id==='sdCard') {
          const progress=action?.id===id ? t : 1;
          const out=removed.has(id)?progress:1-progress;
          // Lift vertically out of J4 before moving to a fixed bench position.
          g.position.copy(slide).add(offset('board',t));
          g.position.y+=.020*Math.min(1,out/.45);
          g.position.lerp(millimetres(components[id][3]),Math.max(0,(out-.45)/.55));
        } else {
          g.position.add(offset(id,t));
          if (cartridge.includes(id) && id!=='sled') g.position.add(slide);
          if (head.includes(id) && id!=='board' && (!removed.has(id) || id==='sdLid')) g.position.add(offset('board',t));
        }
      }
      if (id==='antenna') {
        const turn = action?.id===id ? (removed.has(id)?t:1-t) : 0;
        const angle = Math.min(1,turn/.6)*Math.PI*12;
        g.rotation.y=angle;
        g.position.x+=.022*(Math.cos(angle)-1);g.position.z-=.022*Math.sin(angle);
      }
      for (const mesh of g.children) {
        if (id==='sdLid') {
          const progress=action?.id===id ? t : 1;
          const open=removed.has(id)?progress:1-progress;
          const angle=stack || inspectOnly ? 0 : open*105*Math.PI/180;
          const [x,y]=mesh.userData.pivot;
          mesh.rotation.z=angle;
          mesh.position.set(x*(1-Math.cos(angle))+y*Math.sin(angle),y*(1-Math.cos(angle))-x*Math.sin(angle),0);
        }
        if (id==='radioClips') {
          const travel = action?.id===id ? (removed.has(id)?t:1-t) : Number(removed.has(id));
          mesh.position.z = stack || inspectOnly ? 0 : (mesh.name==='radioClipFront' ? 1 : -1)*.022*travel;
        }
        if (id==='coax') {
          // Lift the plug before the stack moves. Keep the cable's jack end fixed.
          const travel = action?.id==='sled' ? (removed.has('sled')?t:1-t) : Number(removed.has('sled'));
          const lift = stack || inspectOnly ? 0 : Math.min(1,travel/.18)*.0008;
          if (mesh.name==='uflPlug') mesh.position.y=lift;
          else {
            // Tilt the side-exit cable about the fixed jack, not its thickness.
            const box=mesh.geometry.boundingBox;
            const length=box.max.x-box.min.x;
            mesh.rotation.z=Math.atan2(lift,length);
            mesh.position.y=-box.min.x*Math.sin(mesh.rotation.z);
            mesh.position.x=box.min.y*Math.sin(mesh.rotation.z);
          }
        }
        if (mesh.userData.seated) {
          // Withdraw together before the parent moves. Reverse this sequence on refit.
          const progress = action?.id===id ? t : 1;
          const travel = removed.has(id) ? progress : 1-progress;
          const release = stack || inspectOnly ? 0 : Math.min(1, travel/.3);
          const axis = id==='cap' ? 'y' : 'z';
          mesh.position.copy(mesh.userData.seated);
          mesh.position[axis] += release * (id==='cap' ? -.01 : .009);
          mesh.rotation[axis] = release * Math.PI * 4;
        }
        const partOfSelection = selected==='sled' && cartridge.includes(id) && !removed.has(id);
        const faded = selected && installed && id!==selected && !partOfSelection && !stack && !reading && !inspectOnly;
        const opacity = faded ? .18 : 1;
        mesh.castShadow = !faded;
        if (mesh.material.opacity!==opacity) {
          mesh.material.opacity=opacity; mesh.material.transparent=opacity<1;
          mesh.material.depthWrite=opacity===1; mesh.material.needsUpdate=true;
        }
        if (!reading || id==='screen') include(mesh,g);
      }
    }
    if (action && t===1) action=null;
    bounds.getCenter(centre).negate(); bounds.getSize(size);
    const radius = Math.max(.01,size.length()*.56);
    Object.assign(key.shadow.camera,{left:-radius,right:radius,top:radius,bottom:-radius});
    key.shadow.camera.updateProjectionMatrix();
    // Fit the projected bounds, not the unrotated model. Expand immediately on
    // withdrawal and resize, and ease back in once the moving parts have settled.
    const top=Math.min(h*.25,stamp.offsetTop+stamp.offsetHeight);
    const bottom=Math.min(h*.3,h-footer.offsetTop+8);
    const availableWidth=Math.max(w*.6,w-2*(w-host.parentElement.querySelector('.zoom').offsetLeft));
    const goal=Math.max(.001,size.y*h/(h-top-bottom),size.x*h/availableWidth)*.535;
    span=Math.max(goal,span+(goal-span)*mix);
    tray.position.copy(centre).applyQuaternion(pivot.quaternion.clone().invert());
    const half=span/zoom, shift=half*(top-bottom)/h;
    camera.top=half+shift; camera.bottom=-half+shift; camera.right=half*w/h; camera.left=-camera.right;
    camera.updateProjectionMatrix();
    if (canvas.clientWidth!==w || canvas.clientHeight!==h || canvas.width!==Math.floor(w*renderer.getPixelRatio()) || canvas.height!==Math.floor(h*renderer.getPixelRatio())) renderer.setSize(w,h,false);
    if (stack && drag?.module && drag.d>5) {
      const delta=new THREE.Vector3(drag.dx,-drag.dy,0).multiplyScalar(2*half/h).applyQuaternion(pivot.quaternion.clone().invert());
      for (const group of drag.layers) group.position.add(delta);
    }
    renderer.render(scene,camera);
    if (action || Math.abs(goal-span)>1e-5 || Math.abs(yaw-targetYaw)+Math.abs(pitch-targetPitch)>.001) invalidate();
    else last=0;
  }
  function hit(e) {
    const rect=canvas.getBoundingClientRect();
    ray.setFromCamera(new THREE.Vector2(2*(e.clientX-rect.left)/rect.width-1,1-2*(e.clientY-rect.top)/rect.height),camera);
    return ray.intersectObjects(tray.children.filter(g=>g.visible),true)[0]?.object;
  }
  const pick=e=>hit(e)?.userData.part;
  function rotate(x,y) { targetYaw+=x; targetPitch=THREE.MathUtils.clamp(targetPitch+y,-Math.PI/2,Math.PI/2); invalidate(); }
  canvas.onpointerdown=e=>{
    if (!e.isPrimary || e.button!==0) return;
    host.focus({preventScroll:true}); canvas.setPointerCapture(e.pointerId);
    const mesh=stack && !stack.closed ? hit(e) : null;
    const id=mesh?.userData.part;
    const module=id && (battery.includes(id)?'battery':head.includes(id)?'head':'usb');
    const layers=mesh?.parent===second ? [second] : (module==='battery'?battery:module==='head'?head:['power']).map(key=>groups.get(key));
    drag={x:e.clientX,y:e.clientY,d:0,dx:0,dy:0,module,layers};
  };
  canvas.onpointermove=e=>{
    if (!e.isPrimary) return;
    if (!drag) {
      const id=pick(e);
      canvas.style.cursor=id?'pointer':'grab';
      canvas.title=id ? (components[id] ?? boardInfo[id])[0] : '';
      return;
    }
    const x=e.clientX-drag.x,y=e.clientY-drag.y;
    drag.d+=Math.hypot(x,y); drag.x=e.clientX;drag.y=e.clientY;
    if (drag.module && drag.d>5) {
      drag.dx+=x;drag.dy+=y;invalidate();
      document.querySelector('aside').classList.toggle('drop',Boolean(document.elementFromPoint(e.clientX,e.clientY)?.closest('aside')));
    } else if (drag.d>4) rotate(x*.009,y*.009);
  };
  canvas.onlostpointercapture=()=>{drag=null;document.querySelector('aside').classList.remove('drop');invalidate();};
  canvas.onpointerup=e=>{
    if (!drag || !e.isPrimary) return;
    if (drag.d<=4) onPick(pick(e));
    else if (stack && drag.module && document.elementFromPoint(e.clientX,e.clientY)?.closest('aside')) onRemove(drag.module);
  };
  host.onkeydown=e=>{
    const directions={ArrowLeft:[-.2,0],ArrowRight:[.2,0],ArrowUp:[0,-.2],ArrowDown:[0,.2]};
    if (e.key==='Home') pose('hero');
    else if (Object.hasOwn(directions,e.key)) rotate(...directions[e.key]);
    else return;
    e.preventDefault();
  };
  canvas.addEventListener('webglcontextlost',onFailure);
  window.addEventListener('pagehide',e=>{ if (!e.persisted) {environment.dispose();display?.dispose();renderer.dispose();} });
  function capture() {
    const ratio=renderer.getPixelRatio();
    try {
      renderer.setPixelRatio(Math.min(3,3200/Math.max(host.clientWidth,host.clientHeight)));
      renderer.render(scene,camera);
      const a=document.createElement('a'); a.href=canvas.toDataURL();a.download='omnipotent.png';a.click();
    } finally { renderer.setPixelRatio(ratio); invalidate(); }
  }
  host.tabIndex=0; host.append(canvas);
  new ResizeObserver(invalidate).observe(host);
  return {update,pose,boards,lighting,palette,capture,zoom(factor){zoom=THREE.MathUtils.clamp(zoom*factor,.4,6);invalidate();}};
}
