import * as T from 'three';
import {GLTFLoader} from 'three/addons/loaders/GLTFLoader.js';
import {rope,slider,timestep} from './rope.mjs';
import {braid} from './braid.mjs';
import {grip} from './grip.mjs';

function makeCord({nodes,lengths}){
  const {material,undyed}=braid();
  const path=new T.CatmullRomCurve3(nodes);
  const rings=lengths.length*3,sides=10;
  const geometry=new T.TubeGeometry(path,rings,.9,sides);
  const mesh=new T.Mesh(geometry,material);
  mesh.frustumCulled=false;
  const samples=Array.from({length:rings+1},()=>new T.Vector3());
  const circle=Array.from({length:sides+1},(_,i)=>[Math.cos(2*Math.PI*i/sides),Math.sin(2*Math.PI*i/sides)]);
  const tangent=new T.Vector3(),normal=new T.Vector3(),u=new T.Vector3(),v=new T.Vector3();
  const {position,normal:normals,uv}=geometry.attributes;
  position.setUsage(T.DynamicDrawUsage);normals.setUsage(T.DynamicDrawUsage);
  // Material coordinates in unloaded millimetres, independent of the pose.
  let distance=0;
  for(let i=0;i<=rings;i++){
    if(i)distance+=lengths[Math.floor((i-1)/3)]/3;
    for(let j=0;j<=sides;j++)uv.setXY(i*(sides+1)+j,distance/7,j/sides);
  }
  function bend(rotation){
    for(let i=0;i<=rings;i++)path.getPoint(i/rings,samples[i]);
    u.set(0,0,1).applyQuaternion(rotation);
    for(let i=0;i<=rings;i++){
      const point=samples[i];
      tangent.subVectors(samples[Math.min(i+1,rings)],samples[Math.max(i-1,0)]).normalize();
      v.crossVectors(tangent,u).normalize();u.crossVectors(v,tangent);
      for(let j=0;j<=sides;j++){
        const k=i*(sides+1)+j;
        normal.copy(u).multiplyScalar(-circle[j][0]).addScaledVector(v,circle[j][1]);
        normals.setXYZ(k,normal.x,normal.y,normal.z);
        position.setXYZ(k,point.x+.9*normal.x,point.y+.9*normal.y,point.z+.9*normal.z);
      }
    }
    position.needsUpdate=normals.needsUpdate=true;
  }
  return {mesh,bend,undyed};
}

export async function companion(contact){
  const {scene:model}=await new GLTFLoader().loadAsync('/assets/models/omnipotent/button.glb');
  const body=new T.Group(),lock=new T.Group(),line=rope(contact),cord=makeCord(line);
  for(const part of [...model.children]){
    part.scale.setScalar(1000);
    (part.name.includes('Lock')?lock:body).add(part);
  }
  const button=body.getObjectByName('Membrane');
  const tintGrip=grip(body);
  const root=new T.Group();
  root.add(body,lock,cord.mesh);
  const x=new T.Vector3(),y=new T.Vector3(),z=new T.Vector3(),basis=new T.Matrix4();
  const [a,b,c,d]=slider.map(i=>line.nodes[i]);
  function dress(){
    // The actual port positions determine the lock pose, not the hub rotation.
    lock.position.copy(a).add(b).add(c).add(d).multiplyScalar(.25);
    x.copy(c).add(d).sub(a).sub(b);
    y.copy(b).add(d).sub(a).sub(c).normalize();
    z.crossVectors(x,y).normalize();x.crossVectors(y,z);
    lock.quaternion.setFromRotationMatrix(basis.makeBasis(x,y,z));
    cord.bend(body.quaternion);
  }

  function palette(shell,trim,paper,ink){
    tintGrip(shell,trim);
    lock.getObjectByName('LockPlunger').material.color.set(shell);
    lock.getObjectByName('CordLockEnvelope').material.color.set(ink);
    cord.mesh.material.color.set(shell);
    cord.undyed.set(paper);
  }
  return {root,body,button,line,dress,palette};
}

export async function mount(figure,colours){
  const poster=figure.querySelector('img'),hint=figure.querySelector('figcaption');
  const reduced=matchMedia('(prefers-reduced-motion: reduce)');
  const {root,body,button,line,dress,palette}=await companion();
  const renderer=new T.WebGLRenderer({alpha:true,antialias:true});
  const canvas=renderer.domElement;
  const scene=new T.Scene(),camera=new T.OrthographicCamera(-40,40,40,-40,.1,300);
  camera.position.z=150;
  const key=new T.DirectionalLight(0xfff6ec,2.2),rim=new T.DirectionalLight(0xffffff,2);
  key.position.set(-4,6,4);rim.position.set(5,1,-3);
  scene.add(root,new T.HemisphereLight(0xfffaff,0xb6a99f,1.5),key,rim);
  const initial=new T.Quaternion().setFromEuler(new T.Euler(.16,-.84,2.78));
  body.quaternion.copy(initial);
  line.reset(initial);
  let visible=false,frame=0,last=0,accumulator=0,quiet=0,drag=null,pressUntil=0;
  const velocity=new T.Vector2(),turn=new T.Quaternion(),axis=new T.Vector3();
  function rotate(dx,dy){
    axis.set(dy,dx,-dx*.68);
    const angle=axis.length();
    if(angle)body.quaternion.premultiply(turn.setFromAxisAngle(axis.normalize(),angle)).normalize();
    quiet=0;
  }
  function request(){
    if(visible&&!frame)frame=requestAnimationFrame(draw);
  }
  function draw(now){
    frame=0;
    const dt=Math.min((now-last)/1000,.05);last=now;
    if(quiet<18){
      if(reduced.matches){
        velocity.set(0,0);line.reset(body.quaternion);quiet=18;
      }else{
        accumulator+=dt;
        while(accumulator>=timestep){
          if(!drag && velocity.lengthSq()>.0004){
            rotate(velocity.x*timestep,velocity.y*timestep);
            velocity.multiplyScalar(.972);
          }
          const moving=line.step(body.quaternion);
          quiet=moving||(!drag && velocity.lengthSq()>.0004)?0:quiet+1;
          accumulator-=timestep;
        }
      }
      dress();
    }
    button.position.z=now<pressUntil?-.48:0;
    renderer.render(scene,camera);
    if(quiet<18||now<pressUntil)request();
  }
  const finish={palette(...colors){
    palette(...colors);
    // The colour engine already runs on the page's animation frame. Do not
    // queue a second timeline, rebuild textures, or wake a sleeping rope.
    if(visible&&!frame)renderer.render(scene,camera);
  }};
  colours.add(finish);

  let zoom=1,focusX=.5,focusY=.5;
  const magnify=document.createElement('button');
  magnify.type='button';magnify.className='magnify';
  function frameView(scale,clientX,clientY){
    const next=T.MathUtils.clamp(scale,1,3.5);
    if(clientX!==undefined){
      const rect=canvas.getBoundingClientRect();
      // Preserve the point under the pinch or wheel, not the cord's bounds.
      const shift=1/zoom-1/next;
      focusX+=((clientX-rect.left)/rect.width-.5)*shift;
      focusY+=((clientY-rect.top)/rect.height-.5)*shift;
    }
    zoom=next;
    const edge=.5/zoom;
    focusX=T.MathUtils.clamp(focusX,edge,1-edge);
    focusY=T.MathUtils.clamp(focusY,edge,1-edge);
    magnify.textContent=zoom>1?'Fit view':'Zoom in';
    const span=106,height=span/zoom,width=height*figure.clientWidth/figure.clientHeight;
    camera.left=((focusX-.5)*zoom-.5)*width;camera.right=camera.left+width;
    camera.top=20-focusY*span+height/2;
    camera.bottom=camera.top-height;
    camera.updateProjectionMatrix();request();
  }
  magnify.onclick=()=>{focusX=.5;focusY=.37;frameView(zoom>1?1:1.7);};
  function reset(){
    body.quaternion.copy(initial);line.reset(initial);velocity.set(0,0);quiet=0;frameView(1);
  }
  function press(){pressUntil=performance.now()+150;request();}
  const touches=new Map();
  function spread(){const [a,b]=touches.values();return Math.hypot(a.x-b.x,a.y-b.y);}
  canvas.addEventListener('pointerdown',e=>{
    if(e.button!==0)return;
    canvas.setPointerCapture(e.pointerId);
    touches.set(e.pointerId,e);
    drag=touches.size===1?{x:e.clientX,y:e.clientY,time:e.timeStamp,moved:false}:null;
    velocity.set(0,0);
  });
  canvas.addEventListener('pointermove',e=>{
    if(!touches.has(e.pointerId))return;
    const distance=touches.size===2?spread():0;
    touches.set(e.pointerId,e);
    if(distance){
      const [p,q]=touches.values();
      frameView(zoom*spread()/distance,(p.x+q.x)/2,(p.y+q.y)/2);return;
    }
    if(!drag)return;
    const dx=e.clientX-drag.x,dy=e.clientY-drag.y;
    if(!drag.moved&&Math.hypot(dx,dy)<4)return;
    rotate(dx*.014,dy*.014);
    velocity.set(dx,dy).multiplyScalar(14/Math.max(8,e.timeStamp-drag.time)).clampLength(0,10);
    drag={x:e.clientX,y:e.clientY,time:e.timeStamp,moved:true};request();
  });
  canvas.addEventListener('lostpointercapture',e=>{
    touches.delete(e.pointerId);
    if(!drag)return;
    if(e.timeStamp-drag.time>90)velocity.set(0,0);
    drag=null;request();
  });
  canvas.addEventListener('pointercancel',e=>{touches.delete(e.pointerId);drag=null;velocity.set(0,0);});
  canvas.addEventListener('pointerup',()=>{if(drag&&!drag.moved)press();});
  canvas.addEventListener('wheel',e=>{
    if(e.ctrlKey||canvas!==document.activeElement||zoom===1&&e.deltaY>0)return;
    e.preventDefault();frameView(zoom*Math.exp(-e.deltaY*.002),e.clientX,e.clientY);
  },{passive:false});
  canvas.addEventListener('keydown',e=>{
    const step={ArrowUp:[0,-.26],ArrowDown:[0,.26],ArrowLeft:[-.26,0],ArrowRight:[.26,0]}[e.key];
    if(step){velocity.set(0,0);rotate(...step);request();}
    else if(e.key==='Home')reset();
    else if(e.key==='+'||e.key==='=')frameView(zoom*1.3);
    else if(e.key==='-')frameView(zoom/1.3);
    else if(e.key==='Enter'||e.key===' ')press();
    else return;
    e.preventDefault();
  });
  canvas.tabIndex=0;canvas.setAttribute('role','group');
  canvas.setAttribute('aria-label','Companion button. Drag or use arrow keys to rotate. Plus and minus to zoom. Enter to press. Home to reset.');
  canvas.addEventListener('webglcontextlost',()=>{
    visible=false;canvas.remove();magnify.remove();poster.hidden=false;hint.hidden=true;
    observer.disconnect();resize.disconnect();cancelAnimationFrame(frame);
    reduced.removeEventListener('change',reset);colours.remove(finish);renderer.dispose();
  });
  const resize=new ResizeObserver(()=>{
    renderer.setPixelRatio(Math.min(devicePixelRatio,1.5));
    renderer.setSize(figure.clientWidth,figure.clientHeight,false);frameView(zoom);
  });
  const observer=new IntersectionObserver(([entry])=>{
    visible=entry.isIntersecting;
    if(visible)request();else{cancelAnimationFrame(frame);frame=0;last=0;}
  });
  reduced.addEventListener('change',reset);
  figure.append(canvas,magnify);poster.hidden=true;hint.hidden=false;
  resize.observe(figure);observer.observe(figure);
}
