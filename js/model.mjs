import * as THREE from 'three';
import { assemblyPaint } from './paint.mjs';
import { loadAssembly, separate } from './assembly.mjs';
import { lightStudio, sizeStudio } from './studio.mjs';
import { modelPose, smoothstep } from './state.mjs';
import { epaperMaterial } from './epaper-material.mjs';
import { collectionContent } from './collections.mjs';

export async function createModel(host, { onReady, onFailure, onPose = () => {}, onViewChange = () => {}, maxZoom = 1, screenCanvas, loadAttachment }) {
  // A supplied drawing already owns its ink. Only the scroll-driven reference
  // model needs the dynamic collection and refresh states from WASM.
  const display = screenCanvas ? null : (await import('./epaper.mjs')).createEpaperSurface();
  const renderer = new THREE.WebGLRenderer({ alpha: true, antialias: true, powerPreference: 'low-power' });
  renderer.setClearColor(0x000000, 0);
  renderer.domElement.setAttribute('aria-hidden', 'true');
  host.append(renderer.domElement);
  const scene = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(-1.4, 1.4, 1.4, -1.4, 0.01, 20);
  camera.position.z = 5;
  const environment = lightStudio(renderer, scene);
  // Inspection is a separate parent transform, so scrolling can still animate the assembly.
  const inspection = new THREE.Group(); scene.add(inspection);
  const assembly = new THREE.Group(); inspection.add(assembly);
  const viewUp = new THREE.Vector3(0, 1, 0);
  const viewRight = new THREE.Vector3(1, 0, 0);
  const yawRotation = new THREE.Quaternion(), pitchRotation = new THREE.Quaternion();
  let viewYaw = 0, viewPitch = 0, drag = null;
  const paper = epaperMaterial(screenCanvas ?? display.canvas, renderer);
  let model, panel, attachment;
  let disposed = false, visible = true, frame = 0, currentSeated = 0, transition = null;
  let displayKey = '', modelScale = 1;
  let latest = { progress: 0, separated: null, reduced: false, collection: null, collecting: false };
  function refreshInk() { paper.map.needsUpdate = true; requestRender(); }
  const unsubscribe = display?.subscribe(refreshInk);
  screenCanvas?.addEventListener('change', refreshInk);

  function render(now = performance.now()) {
    frame = 0;
    if (disposed || !visible) return;
    const width = host.clientWidth, height = host.clientHeight;
    if (width <= 0 || height <= 0) return;
    sizeStudio(renderer, width, height, maxZoom);
    if (model) {
      const pose = modelPose(latest.progress, latest.separated, latest.reduced);
      assembly.rotation.set(0, pose.yaw, pose.roll);
      currentSeated = pose.seated;
      let state = pose.screen;
      if (transition && !latest.reduced) {
        const elapsed = now - transition.started;
        currentSeated = THREE.MathUtils.lerp(transition.from, pose.seated, smoothstep(elapsed / 600));
        if (currentSeated < 0.999) state = 'blank';
        else if (elapsed < 760) state = 'refresh';
        if (elapsed >= 760) transition = null;
      }
      // Frame the pose being drawn, not the previous frame's separation.
      const ratio = width / height;
      const halfHeight = Math.max((loadAttachment ? .091 : .082) + .036 * (1 - currentSeated),
        (loadAttachment ? .068 : .049) / ratio);
      // Fixed clearance for the antenna under the hero headline. The swinging
      // cord must never drive camera bounds or change the inspection pivot.
      const centerY = loadAttachment ? .0065 : 0;
      camera.left = -halfHeight * ratio; camera.right = halfHeight * ratio;
      camera.top = centerY + halfHeight; camera.bottom = centerY - halfHeight;
      camera.updateProjectionMatrix();
      separate(model, .43 * (1 - currentSeated));
      const bottom = model.getObjectByName('screw1').position.y - .005;
      model.position.y = -(.131 + bottom) / 2;
      const targetScale = latest.collecting && width >= 500 ? 0.84 : 1;
      modelScale = latest.reduced ? targetScale : THREE.MathUtils.lerp(modelScale, targetScale, 0.22);
      if (Math.abs(modelScale - targetScale) < 0.001) modelScale = targetScale;
      assembly.scale.setScalar(modelScale);
      if (screenCanvas) {
        state = 'daylight';
      } else if (latest.collection && currentSeated >= 0.999) {
        const key = `collection:${latest.collection.loaded}`;
        if (key !== displayKey) display.setContent(collectionContent(latest.collection));
        displayKey = key;
        state = latest.collection.complete ? 'ready' : 'collections';
      } else {
        display.setState(state);
        displayKey = state;
      }
      scene.updateMatrixWorld(true);
      if (attachment?.update(now, latest.reduced)) requestRender();
      const screenPosition = new THREE.Box3().setFromObject(panel).getCenter(new THREE.Vector3()).project(camera);
      const screenAnchor = { x: (screenPosition.x + 1) / 2, y: (1 - screenPosition.y) / 2 };
      host.dataset.seated = currentSeated.toFixed(3);
      host.dataset.screen = state;
      host.dataset.loaded = String(latest.collection?.loaded || 0);
      onPose({ seated: currentSeated, screen: state, screenAnchor });
      if (transition || modelScale !== targetScale) requestRender();
    }
    renderer.render(scene, camera);
    if (model && onReady) {
      onReady();
      onReady = null;
    }
  }
  function requestRender() {
    if (!frame && !disposed && visible) frame = requestAnimationFrame(render);
  }
  function setView(yaw, pitch) {
    viewYaw = Math.atan2(Math.sin(yaw), Math.cos(yaw));
    viewPitch = THREE.MathUtils.clamp(pitch, -Math.PI / 2 + 0.05, Math.PI / 2 - 0.05);
    yawRotation.setFromAxisAngle(viewUp, viewYaw);
    pitchRotation.setFromAxisAngle(viewRight, viewPitch);
    inspection.quaternion.multiplyQuaternions(pitchRotation, yawRotation);
    host.dataset.viewYaw = viewYaw.toFixed(4);
    host.dataset.viewPitch = viewPitch.toFixed(4);
    onViewChange({ rotated:Math.abs(viewYaw) + Math.abs(viewPitch) > 0.0001 });
    requestRender();
  }
  const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)');
  let coast;
  function endDrag(event) {
    if (!drag || event.pointerId !== drag.id) return;
    const {id, speed, time} = drag;
    drag = null;
    if (event.type === 'pointerup' && event.timeStamp - time < 80 && Math.abs(speed) > .0004) {
      const start = performance.now(), from = viewYaw;
      function glide(now) {
        if (disposed || !visible || reducedMotion.matches) return;
        const remaining = Math.exp(-Math.max(0, now - start) / 185);
        setView(from + speed * 185 * (1 - remaining), viewPitch);
        if (remaining > .005) coast = requestAnimationFrame(glide);
      }
      coast = requestAnimationFrame(glide);
    }
    host.classList.remove('is-dragging');
    if (renderer.domElement.hasPointerCapture(id)) renderer.domElement.releasePointerCapture(id);
  }
  function resetView() {
    if (disposed) return;
    if (drag) endDrag({ pointerId:drag.id });
    cancelAnimationFrame(coast);
    setView(0, 0);
  }
  function pointerDown(event) {
    if (!model || !event.isPrimary || event.button !== 0 || drag) return;
    cancelAnimationFrame(coast);
    drag = { id:event.pointerId, x:event.clientX, y:event.clientY, time:event.timeStamp, speed:0 };
    renderer.domElement.setPointerCapture(event.pointerId);
    host.classList.add('is-dragging');
    if (event.pointerType !== 'touch') {
      event.preventDefault();
      host.focus({ preventScroll:true });
    }
  }
  function pointerMove(event) {
    if (!drag || event.pointerId !== drag.id) return;
    const rect = host.getBoundingClientRect();
    const dx = event.clientX - drag.x, dy = event.clientY - drag.y;
    drag.x = event.clientX; drag.y = event.clientY;
    // One-finger vertical swipes remain native page scrolling on touchscreens.
    const tilt = event.pointerType === 'touch' ? 0 : dy / Math.max(rect.height, 1) * Math.PI;
    const turn = dx / Math.max(rect.width, 1) * Math.PI * 2;
    const dt = Math.max(8, event.timeStamp - drag.time);
    drag.speed = THREE.MathUtils.clamp(turn / dt, -.009, .009);
    drag.time = event.timeStamp;
    setView(viewYaw + turn, viewPitch + tilt);
  }
  function keyDown(event) {
    if (!model || event.altKey || event.ctrlKey || event.metaKey) return;
    cancelAnimationFrame(coast);
    const step = Math.PI / 12;
    switch (event.key) {
      case 'ArrowLeft': setView(viewYaw - step, viewPitch); break;
      case 'ArrowRight': setView(viewYaw + step, viewPitch); break;
      case 'ArrowUp': setView(viewYaw, viewPitch - step); break;
      case 'ArrowDown': setView(viewYaw, viewPitch + step); break;
      case 'Home': resetView(); break;
      default: return;
    }
    event.preventDefault();
  }
  renderer.domElement.addEventListener('pointerdown', pointerDown);
  renderer.domElement.addEventListener('pointermove', pointerMove);
  for (const event of ['pointerup', 'pointercancel', 'lostpointercapture']) renderer.domElement.addEventListener(event, endDrag);
  host.addEventListener('keydown', keyDown);

  function update(state) {
    if (state.separated !== undefined && state.separated !== latest.separated && state.separated !== null) {
      transition = { from: currentSeated, started: performance.now() };
    }
    if (state.separated === null || state.reduced === true) transition = null;
    latest = { ...latest, ...state };
    requestRender();
  }
  const resize = new ResizeObserver(requestRender); resize.observe(host);
  const intersection = new IntersectionObserver(([entry]) => { visible = entry.isIntersecting; if (visible) requestRender(); });
  intersection.observe(host);
  function releaseModel(root) {
    const textures = new Set(), materials = new Set(), geometries = new Set();
    root.traverse((object) => {
      if (!object.isMesh) return;
      geometries.add(object.geometry);
      for (const material of Array.isArray(object.material) ? object.material : [object.material]) {
        materials.add(material);
        for (const value of Object.values(material)) if (value?.isTexture) textures.add(value);
      }
    });
    textures.forEach((item) => item.dispose());
    materials.forEach((material) => material.dispose());
    geometries.forEach((geometry) => geometry.dispose());
  }
  function dispose() {
    if (disposed) return;
    disposed = true;
    if (drag) endDrag({ pointerId:drag.id });
    renderer.domElement.removeEventListener('pointerdown', pointerDown);
    renderer.domElement.removeEventListener('pointermove', pointerMove);
    for (const event of ['pointerup', 'pointercancel', 'lostpointercapture']) renderer.domElement.removeEventListener(event, endDrag);
    host.removeEventListener('keydown', keyDown);
    host.setAttribute('aria-hidden', 'true');
    for (const name of ['tabindex', 'role', 'aria-label', 'aria-describedby']) host.removeAttribute(name);
    cancelAnimationFrame(coast);
    cancelAnimationFrame(frame); resize.disconnect(); intersection.disconnect(); unsubscribe?.(); display?.dispose();
    screenCanvas?.removeEventListener('change', refreshInk);
    if (model) releaseModel(model);
    if (!panel) { paper.map.dispose(); paper.dispose(); }
    environment.dispose(); renderer.dispose(); renderer.domElement.remove();
  }
  renderer.domElement.addEventListener('webglcontextlost', (event) => {
    event.preventDefault(); dispose(); onFailure();
  });
  try {
    model = await loadAssembly();
    if (disposed) { releaseModel(model); return { update, dispose, resetView }; }
    panel = model.getObjectByName('epaper_surface');
    panel.material = paper;
    assembly.add(model);
    host.removeAttribute('aria-hidden');
    host.tabIndex = 0;
    host.setAttribute('role', 'group');
    host.setAttribute('aria-label', loadAttachment
      ? 'Rotatable 3D concept: Omnipotent with its magnetic companion button and removable power base'
      : 'Rotatable 3D concept: Omnipotent with a removable power base');
    host.setAttribute('aria-describedby', 'model-instructions');
    setView(0, 0);
    const paint = assemblyPaint(model, requestRender);
    let finish;
    function palette(...colors) {
      finish = colors;
      paint(...colors);
      attachment?.palette(...colors);
    }
    // A delayed or failed accessory must not hold up the live screen.
    if (loadAttachment) loadAttachment().then(value => {
      if (disposed) { releaseModel(value.root); return; }
      attachment = value;
      model.add(value.root);
      if (finish) value.palette(...finish);
      requestRender();
    }).catch(error => console.warn('Accessory preview unavailable', error));
    // Let the caller set the initial finish and view before exposing the canvas.
    requestRender();
    return { update, dispose, resetView, setView, palette };
  } catch (error) {
    dispose(); throw error;
  }
}
