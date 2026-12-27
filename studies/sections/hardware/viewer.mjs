import * as THREE from 'three';
import {head, battery, cartridge, loadAssembly, loadBoards, separate} from '../../../js/assembly.mjs';
import {lightStudio,sizeStudio} from '../../../js/studio.mjs';
import {assemblyPaint} from '../../../js/paint.mjs';
import {railPosition, layerOffsets} from './mechanics.mjs';

function assemblyPose(model,step){
  const {progress,clearance}=railPosition(step);
  separate(model,progress);
  if(clearance>0){
    for(const mesh of model.children){
      if(mesh.userData.part==='cap'||cartridge.includes(mesh.userData.part))mesh.position.y-=clearance;
    }
  }
  const cap=model.getObjectByName('cap_red').position.y;
  const bolt=model.getObjectByName('screw1').position.y;
  const sled=model.getObjectByName('cradle').position.y;
  // Only span the exposed portions of the fastener axes.
  const lines=[];
  for(const [x,z] of [[-.02879,.01328],[.03296,-.01036]]){
    if(bolt+.0042<cap-.005)lines.push([x,z,bolt+.0042,cap-.005]);
    if(cap<sled)lines.push([x,z,cap,sled]);
  }
  if(clearance>0)for(const x of [-.034,.034])lines.push([x,0,-clearance,0]);
  return lines;
}

function makeStack(model){
  const board=new THREE.Group(),sled=new THREE.Group(),base=new THREE.Group();
  for(const mesh of [...model.children]){
    const {part}=mesh.userData;
    model.remove(mesh);
    if(head.includes(part))board.add(mesh);
    if(battery.includes(part)&&part!=='cover')sled.add(mesh);
  }
  const second=sled.clone();
  let loading;
  return {
    async loadBase(){
      loading??=loadBoards().then(boards=>{
        for(const mesh of [...boards.children])if(mesh.userData.part==='power'){mesh.castShadow=mesh.receiveShadow=true;base.add(mesh);}
        base.scale.z=-1; // Convert KiCad STEP orientation to the rail study's axes.
      });
      await loading;
    },
    pose(count,amount){
      const offsets=layerOffsets(count,amount);
      const layers=count?[board,sled,second]:[board,base];
      model.clear();
      offsets.forEach((y,i)=>{layers[i].position.y=y;model.add(layers[i]);});
      const lines=[];
      for(const x of [-.011,.011]){
        lines.push([x,-.009,.081,.081+offsets[0]]);
        if(count===2)lines.push([x,-.009,offsets[2]+.08,0]);
      }
      return lines;
    },
  };
}

export async function viewer(host,lab,fail,stackView,pull){
  const canvas=document.createElement('canvas');
  const context=canvas.getContext('webgl2',{alpha:true,antialias:true,powerPreference:'low-power'});
  if(!context)throw new Error('WebGL unavailable');
  const model=await loadAssembly();
  const renderer=new THREE.WebGLRenderer({canvas,context,alpha:true,antialias:true});
  const camera=new THREE.OrthographicCamera(-1,1,1,-1,.01,10);
  camera.position.z=1;
  const scene=new THREE.Scene();
  const environment=lightStudio(renderer,scene);
  scene.add(model);
  renderer.shadowMap.enabled=true;
  const key=scene.children.find(x=>x.isDirectionalLight);
  key.castShadow=true;
  key.shadow.normalBias=.00014;
  key.shadow.bias=-.0002;
  key.shadow.mapSize.set(1024,1024);
  Object.assign(key.shadow.camera,{left:-.17,right:.17,top:.17,bottom:-.17,
    near:key.position.length()-.3,far:key.position.length()+.3});
  key.shadow.camera.updateProjectionMatrix();
  for(const mesh of model.children)mesh.castShadow=mesh.receiveShadow=true;
  scene.environmentIntensity=.83;
  const initialYaw=stackView ? -.54 : -.42;
  const initialPitch=.48;
  let yaw=initialYaw,pitch=initialPitch,frame=0,drag,pose,motion,amount=1,disposed=false;
  const bounds=new THREE.Box3();
  const guides=host.querySelector('path');
  const paint=assemblyPaint(model,request);
  const stack=stackView?makeStack(model):null;
  const unwatch=lab.watch(s=>paint(...lab.finishes[s.finish]));
  const resize=new ResizeObserver(request);
  resize.observe(host);
  function request(){if(!frame&&!disposed)frame=requestAnimationFrame(render);}
  function render(now){
    frame=0;
    const w=host.clientWidth,h=host.clientHeight;
    if(!w||!h||pose===undefined)return;
    sizeStudio(renderer,w,h);
    if(motion){
      const t=THREE.MathUtils.smoothstep(now-motion.start,0,500);
      amount=THREE.MathUtils.lerp(motion.from,motion.to,t);
      if(t<1)request();else motion=null;
    }
    const lines=stack?stack.pose(pose.batteries,amount):assemblyPose(model,pose);
    const spread=!stack&&w/h>1.35;
    const roll=stack ? 0 : spread ? -1.04 : -.61;
    model.rotation.set(pitch,yaw,roll,'ZXY');
    bounds.setFromObject(model);
    const center=bounds.getCenter(new THREE.Vector3());
    const size=bounds.getSize(new THREE.Vector3());
    // End-on views lose the diagonal clearance between the two captions.
    const tilt=THREE.MathUtils.smoothstep(Math.abs(pitch),.5,1.16);
    const width=spread ? w*THREE.MathUtils.lerp(.47+.22*pose/3,.415,tilt) : w;
    const px=.93*Math.min(width/size.x,h/size.y);
    if(spread)center.x-=w*.03/px;
    camera.left=center.x-w/(2*px);camera.right=center.x+w/(2*px);
    camera.top=center.y+h/(2*px);camera.bottom=center.y-h/(2*px);
    camera.updateProjectionMatrix();
    const axis=(x,y,z)=>{
      const p=new THREE.Vector3(x,y,z).applyMatrix4(model.matrixWorld);
      return `${(p.x-camera.left)*px} ${(camera.top-p.y)*px}`;
    };
    guides.setAttribute('d',lines.map(([x,z,a,b])=>`M${axis(x,a,z)}L${axis(x,b,z)}`).join(''));
    renderer.render(scene,camera);
    host.dataset.rendered='live';
  }
  canvas.tabIndex=0;canvas.setAttribute('role','group');
  canvas.setAttribute('aria-label','Rotate assembly with arrow keys. Home resets the view.');
  canvas.title=stackView?'Drag to turn':'Drag the sled to slide it. Drag the shell to turn.';
  const turn=(x,y)=>{yaw+=x;pitch=THREE.MathUtils.clamp(pitch+y,-1.4,1.4);request();};
  function reset(){yaw=initialYaw;pitch=initialPitch;request();}
  host.parentElement.querySelector('.reset').onclick=reset;
  canvas.onkeydown=e=>{
    if(e.altKey||e.ctrlKey||e.metaKey)return;
    switch(e.key){
      case 'ArrowLeft':turn(-.2,0);break;
      case 'ArrowRight':turn(.2,0);break;
      case 'ArrowUp':turn(0,-.2);break;
      case 'ArrowDown':turn(0,.2);break;
      case 'Home':reset();break;
      default:return;
    }
    e.preventDefault();
  };
  const ray=new THREE.Raycaster();
  canvas.onpointerdown=e=>{
    if(e.button!==0||!e.isPrimary)return;
    drag={x:e.clientX,y:e.clientY,id:e.pointerId};
    canvas.setPointerCapture(e.pointerId);
    if(!pull)return;
    const rect=canvas.getBoundingClientRect();
    ray.setFromCamera(new THREE.Vector2(2*(e.clientX-rect.left)/rect.width-1,1-2*(e.clientY-rect.top)/rect.height),camera);
    const part=ray.intersectObjects(model.children)[0]?.object.userData.part;
    if(part==='cap'||cartridge.includes(part)){
      const axis=new THREE.Vector3(0,-1,0).applyQuaternion(model.quaternion);
      drag.axis=new THREE.Vector2(axis.x,-axis.y).normalize();drag.start=pose;
    }
  };
  canvas.onpointermove=e=>{
    if(e.pointerId!==drag?.id)return;
    if(drag.axis){
      const delta=new THREE.Vector2(e.clientX-drag.x,e.clientY-drag.y);
      pull(THREE.MathUtils.clamp(drag.start+delta.dot(drag.axis)*6/host.clientHeight,0,3));
      return;
    }
    turn((e.clientX-drag.x)*.009,e.pointerType==='touch'?0:(e.clientY-drag.y)*.006);
    drag.x=e.clientX;drag.y=e.clientY;
  };
  canvas.onlostpointercapture=()=>{drag=null;};
  function fallback(){
    disposed=true;unwatch();resize.disconnect();cancelAnimationFrame(frame);
    environment.dispose();renderer.dispose();canvas.remove();fail();
  }
  canvas.addEventListener('webglcontextlost',fallback);
  host.append(canvas);
  let latest;
  return async value=>{
    latest=value;
    if(stack){
      if(!value.batteries){
        if(pose?.batteries){
          host.dataset.rendered='loading';
          pose=undefined;
        }
        try{await stack.loadBase();}
        catch{fallback();return;}
        if(disposed||latest!==value)return;
      }
      const target=value.fitted?0:1;
      if(lab.reduced.matches||pose?.batteries!==value.batteries){
        amount=target;motion=null;
      }else if(pose.fitted!==value.fitted)motion={from:amount,to:target,start:performance.now()};
    }
    pose=value;request();
  };
}
