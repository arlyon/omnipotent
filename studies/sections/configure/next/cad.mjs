import * as THREE from 'three';
import { head, battery, loadAssembly, loadBoards } from '../../../../js/assembly.mjs';
import { assemblyPaint } from '../../../../js/paint.mjs';
import { lightStudio } from '../../../../js/studio.mjs';
import { createEpaperSurface, displayAvailable } from '../../../../js/epaper.mjs';
import { epaperMaterial } from '../../../../js/epaper-material.mjs';

// The mating axis fixes the camera. Project each CAD layer once at that angle
// so the compositor can move the actual parts at pointer speed, even on touch.
export async function project(stage, lab) {
  const canvas = document.createElement('canvas');
  const context = canvas.getContext('webgl2', { alpha: true, antialias: true, preserveDrawingBuffer: true, powerPreference: 'low-power' });
  if (!context) return;
  const model = await loadAssembly();
  const renderer = new THREE.WebGLRenderer({ canvas, context });
  const scene = new THREE.Scene();
  const environment = lightStudio(renderer, scene);
  scene.environmentIntensity = .85;
  const camera = new THREE.OrthographicCamera(-1, 1, 1, -1, .01, 2);
  camera.position.z = 1;
  const paint = assemblyPaint(model, () => {});
  const display = displayAvailable && createEpaperSurface();
  const screen = model.getObjectByName('epaper_surface');
  if (display) screen.material = epaperMaterial(display.canvas, renderer);
  const shell = new THREE.Group(), board = new THREE.Group(), sled = new THREE.Group();
  for (const mesh of [...model.children]) {
    const { part } = mesh.userData;
    if (head.includes(part)) board.add(mesh);
    else if (battery.includes(part)) {
      if (part !== 'cover') sled.add(mesh);
    } else if (part !== 'coax') shell.add(mesh);
  }

  // Reading the WebGL surface synchronously stalls the whole landing page on
  // software renderers. Wait for the GPU and coalesce repeated finish changes.
  const pending = new Map();
  let busy = false;
  function expose(name, group, width, top, bottom, datum) {
    pending.set(name, { name, group, width, top, bottom, datum });
    if (!busy) render();
  }
  function render() {
    if (disposed || !pending.size) return;
    busy = true;
    const { name, group, width, top, bottom, datum } = pending.values().next().value;
    pending.delete(name);
    const pose = new THREE.Group();
    if (group === shell) pose.rotation.set(.18, -.39, -.10, 'ZXY');
    else pose.rotation.set(.44, -.53, 0);
    group.position.y = -datum / 1000;
    pose.add(group);
    scene.add(pose);
    Object.assign(camera, { left: -width / 2000, right: width / 2000, top: top / 1000, bottom: -bottom / 1000 });
    camera.updateProjectionMatrix();
    const layer=stage.querySelector(`[data-cad="${name}"]`);
    const density=Math.min(12,Math.max(6,Math.ceil(layer.clientWidth*Math.max(2,devicePixelRatio)/width)));
    renderer.setSize(width * density, (top + bottom) * density, false);
    renderer.render(scene, camera);
    scene.remove(pose);
    const fence = context.fenceSync(context.SYNC_GPU_COMMANDS_COMPLETE, 0);
    context.flush();
    function copy() {
      if (disposed || context.isContextLost()) return;
      if (context.clientWaitSync(fence, 0, 0) === context.TIMEOUT_EXPIRED) {
        requestAnimationFrame(copy);
        return;
      }
      context.deleteSync(fence);
      for (const layer of stage.querySelectorAll(`[data-cad="${name}"]`)) {
        const target = layer.querySelector('canvas');
        target.width = canvas.width;
        target.height = canvas.height;
        target.getContext('2d').drawImage(canvas, 0, 0);
        layer.classList.add('rendered');
      }
      if (name === 'shell') stage.classList.add('has-cad');
      if (name === 'usb') stage.classList.add('has-base');
      busy = false;
      render();
    }
    requestAnimationFrame(copy);
  }

  let finish, storage, loading, disposed = false;
  const unwatch = lab.watch(state => {
    if (finish !== state.finish) {
      paint(...lab.finishes[state.finish]);
      if (!finish) expose('board', board, 84, 26, 18, 80);
      expose('sled', sled, 84, 18, 88, 80);
    }
    if (finish !== state.finish || storage !== state.storage) {
      finish = state.finish;
      storage = state.storage;
      if (display) {
        display.setContent({ header: 'OMNIPOTENT', title: finish.toUpperCase(), detail: `${storage} GB`, footer: 'PROTOTYPE', icon: 'sun' });
        screen.material.map.needsUpdate = true;
      }
      expose('shell', shell, 100, 76, 76, 62);
    }
    if (state.usb && !loading) {
      loading = loadBoards().then(boards => {
        if (disposed) return;
        const base = new THREE.Group();
        for (const mesh of [...boards.children]) if (mesh.userData.part === 'power') base.add(mesh);
        base.scale.z = -1;
        expose('usb', base, 84, 17, 25, 4.5795);
      }).catch(() => { /* Keep the labelled A0 drawing if the board file is unavailable. */ });
    }
  });
  canvas.addEventListener('webglcontextlost', () => {
    disposed = true;
    unwatch();
    environment.dispose();
    renderer.dispose();
    stage.classList.remove('has-cad', 'has-base');
    for (const layer of stage.querySelectorAll('.rendered')) layer.classList.remove('rendered');
  });
}
