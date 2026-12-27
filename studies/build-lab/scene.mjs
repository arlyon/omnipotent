import * as T from "three";
import { layoutKits } from "./spares.mjs";
import { cardCount } from './order.mjs';
import { removable } from "/js/bench-state.mjs";
import { serviceParts, plan } from "./assembly.mjs";
import { loadAssembly, loadBoards, head, battery } from "/js/assembly.mjs";
import { lightStudio, sizeStudio } from "/js/studio.mjs";
import { assemblyPaint } from "/js/paint.mjs";
import { epaperMaterial } from "/js/epaper-material.mjs";
import { inkRefresh } from "/js/ink-refresh.mjs";
import { advanceTravel, positionPart, pullAxis, scrub } from "./motion.mjs";
import { cameraGestures } from "./gestures.mjs";

const mm = 0.001;
const reduced = matchMedia("(prefers-reduced-motion:reduce)");
const poses = {
  front: [0, 0],
  right: [-Math.PI / 2, 0],
  top: [0, Math.PI / 2],
  back: [Math.PI, 0],
  hero: [-0.46, 0.24],
};
const vec = (x, y, z) => new T.Vector3(x * mm, y * mm, z * mm);
const home = new T.Vector3();

// One model and one ink surface survive the comparison switcher. Each piece
// keeps its CAD origin; offsets below are presentation travel in millimetres.
export async function studio(display, callbacks) {
  const scene = new T.Scene(),
    rig = new T.Group();
  const camera = new T.OrthographicCamera(-1, 1, 1, -1, 0.001, 4);
  const renderer = new T.WebGLRenderer({ antialias: true, alpha: true });
  const environment = lightStudio(renderer, scene);
  const canvas = renderer.domElement;
  canvas.setAttribute("aria-label", "Rotate the assembly with arrow keys. Select a component to inspect it.");
  canvas.tabIndex = 0;
  const [assembly, boards] = await Promise.all([loadAssembly(), loadBoards()]);
  if (!display) throw Error("The display renderer is unavailable");
  scene.add(rig);
  camera.position.z = 1;
  const parts = new Map(),
    bounds = new Map();
  function add(mesh, id) {
    if (!parts.has(id)) {
      const group = new T.Group();
      group.name = id;
      rig.add(group);
      parts.set(id, group);
    }
    mesh.material = mesh.material.clone();
    mesh.geometry.computeBoundingBox();
    if (id !== "extra" && /^(screw|panelBolt)/.test(mesh.name)) {
      mesh.geometry = mesh.geometry.clone();
      mesh.geometry.boundingBox.getCenter(mesh.position);
      mesh.geometry.center();
      mesh.userData.boltOrigin = mesh.position.clone();
    }
    parts.get(id).add(mesh);
  }
  for (const m of [...assembly.children]) add(m, m.userData.part);
  for (const m of [...boards.children]) if (m.userData.part === "power") add(m, "power");
  for (const id of battery)
    for (const mesh of parts.get(id).children) {
      const copy = mesh.clone();
      copy.userData.source = id;
      add(copy, "extra");
    }
  const panel = rig.getObjectByName("epaper_surface");
  const ink = inkRefresh(display, { value: "partial" }, () => {
    panel.material.map.needsUpdate = true;
    invalidate();
  });
  panel.material = epaperMaterial(ink.canvas, renderer);
  const palette = assemblyPaint(rig, invalidate);
  for (const [id, g] of parts) {
    const box = new T.Box3().setFromObject(g);
    bounds.set(id, box);
    g.userData.goal = new T.Vector3();
  }
  const kits = layoutKits(rig, parts, bounds);
  const pivotLocal=new T.Vector3(),projectedPivot=new T.Vector3();
  const dimensions = (id) =>
    bounds
      .get(id)
      ?.getSize(new T.Vector3())
      .toArray()
      .map((v) => (v / mm).toFixed(1));
  let host,
    frame,
    previous = 0,
    first = true,
    drag,
    state,
    zoom = 1,
    turn = -0.46,
    tilt = 0.24;
  let half = 0.09,
    focused = null;
  const progress = {},
    pan = new T.Vector2();
  function resetZoom() {
    zoom = 1;
    pan.set(0, 0);
    focused = null;
  }
  function magnify(factor, x, y) {
    const old = zoom;
    zoom = T.MathUtils.clamp(zoom * factor, 0.55, 8);
    if (x !== undefined) {
      const rect = canvas.getBoundingClientRect();
      const k = (2 * half * (1 - old / zoom)) / rect.height;
      pan.x += (x - rect.left - rect.width / 2) * k;
      pan.y -= (y - rect.top - rect.height / 2) * k;
    }
    invalidate();
  }
  const eye = new T.Vector3(),
    ray = new T.Raycaster(),
    pointer = new T.Vector2();
  const observer = new ResizeObserver(invalidate);
  function attach(el) {
    host = el;
    observer.disconnect();
    el.prepend(canvas);
    observer.observe(el);
    invalidate();
  }
  function invalidate() {
    if (!frame) frame = requestAnimationFrame(draw);
  }
  function pose(name) {
    const [x, y, z] = Array.isArray(name) ? name : [];
    const [yaw, pitch] = Array.isArray(name)
      ? [x || z ? Math.atan2(-x, z) : 0, Math.atan2(y, Math.hypot(x, z))]
      : poses[name];
    turn = rig.rotation.y + Math.atan2(Math.sin(yaw - rig.rotation.y), Math.cos(yaw - rig.rotation.y));
    tilt = pitch;
    resetZoom();
    invalidate();
  }
  function update(s) {
    const old = state;
    state = s;
    kits.update(s);
    const { variant, macro, isolate, selected, count, usb, spread, hidden } = s;
    if (
      !old ||
      macro !== old.macro ||
      variant !== old.variant ||
      isolate !== old.isolate ||
      (isolate && selected !== old.selected)
    ) {
      pose(macro ? "front" : isolate && (head.includes(selected) || selected === "power") ? "top" : "hero");
      if (!macro && !isolate && variant === "B") {
        turn = -0.33;
        tilt = 0.38;
      }
    }
    if (variant === "A" && old?.selected !== selected) resetZoom();
    if (variant === "A" && !macro && !isolate && !s.movingPart && old?.selected !== selected) {
      if (selected === "cap") pose([0, -1, 1]);
      if (["board", "sdLid", "sdCard", "lora"].includes(selected)) pose([0, 1, 0.35]);
    }
    if (!s.macro && s.isolate && old?.selected !== s.selected)
      pose(head.includes(selected) || selected === "power" ? "top" : "hero");
    for (const [id, g] of parts) {
      const core = head.includes(id),
        cells = battery.includes(id),
        extra = id === "extra",
        usbBoard = id === "power";
      const own = selected === id || (selected === "sled" && cells);
      const scaled = macro || variant === "A" ? 0 : spread;
      const housing = variant === "A" && ["shell", "cap", "screen", "antenna"].includes(id);
      const show = housing
        ? !!(s.cart.shell || s.cart.large)
        : usbBoard
          ? usb && variant!=='A'
          : extra
            ? count > 1 && (variant!=='A'||(!s.cart.shell&&s.cart.large>0))
            : cells
              ? count > 0
              : true;
      g.visible = macro ? !(extra || usbBoard) : isolate ? own : show && !hidden.includes(id);
      if(variant==='A'&&id==='sdCard'&&!cardCount(s.cart))g.visible=false;
      const openCover =
        scaled > 0.42 &&
        !isolate &&
        selected !== "cover" &&
        (variant !== "A" || selected?.startsWith("cell"));
      if (id === "cover" && openCover) g.visible = false;
      const goal = g.userData.goal;
      goal.copy(home);
      if (!isolate && !macro) {
        if (core || cells || extra || usbBoard) {
          goal.x = 105 * mm * scaled;
          if (core) goal.y = (id === "lora" || id === "radioClips" ? 45 : 24) * mm * scaled;
          if (extra) goal.y = -(80 + 13 * scaled) * mm;
          if (usbBoard) goal.y = (76 - 80 * count - 19 * scaled * count) * mm;
        } else if (id === "cap") goal.y = -16 * mm * scaled;
        if (id === "antenna") goal.y = 12 * mm * scaled;
      }
      if(usbBoard)g.scale.z=-1;
      if(variant==='A'&&!isolate){
        const tall=!s.cart.shell&&s.cart.large>0;
        if(extra&&tall)goal.set(0,-.08,0);
      }
      if (first) g.position.copy(goal);
      if (old && ((extra && count > old.count) || (usbBoard && usb && !old.usb)))
        g.position.copy(goal).add(vec(65, -35, 0));
      for (const mesh of g.children) {
        if (mesh.userData.source === "cover") mesh.visible = !openCover;
        const faded =
          !macro &&
          !isolate &&
          selected &&
          !own &&
          variant === "A" &&
          !s.removed.length &&
          !["shell", "screen", "cap", "antenna"].includes(selected);
        if (mesh.material.transparent !== !!faded) mesh.material.needsUpdate = true;
        mesh.material.transparent = !!faded;
        mesh.material.opacity = faded ? 0.16 : 1;
        mesh.material.depthWrite = !faded;
      }
    }
    invalidate();
  }
  function draw(now) {
    frame = 0;
    if (!host || !state) return;
    const w = host.clientWidth,
      h = host.clientHeight;
    if (!w || !h) return;
    const mix =
      first || reduced.matches ? 1 : 1 - Math.exp(-Math.max(0, previous ? now - previous : 16) / 112);
    const dt = first || reduced.matches ? Infinity : previous ? now - previous : 16;
    previous = now;
    const a = state.variant === "A";
    const held = drag?.service && drag.d > 4 ? drag.service : null;
    const large = a && state.cart.large > 0 && !state.cart.shell;
    const { travel, moving: serviceMotion } = advanceTravel(progress, a ? state.removed : [], dt, held);
    let moving = serviceMotion;
    const approach = (a, b) => {
      if (Math.abs(a - b) < 0.000035) return b;
      moving = true;
      return a + (b - a) * mix;
    };
    if (!held) rig.rotation.set(approach(rig.rotation.x, tilt), approach(rig.rotation.y, turn), 0);
    rig.updateMatrixWorld(true);
    const fit = new T.Box3();
    const basket=a&&!state.macro&&!focused&&!state.isolate&&!kits.extent.isEmpty();
    kits.shelf.visible=basket;
    if(basket)fit.copy(kits.extent);
    for (const [id, g] of parts) {
      if (!g.visible) continue;
      const target = g.userData.goal;
      if (a && !state.isolate && id !== "power" && (id !== "extra" || large)) {
        positionPart(g, travel, large);
      } else if (drag?.layers?.includes(g)) g.position.copy(target);
      else if (g.position.distanceToSquared(target) > 1e-10) {
        g.position.lerp(target, mix);
        moving = true;
      } else g.position.copy(target);
      if (!a || state.isolate) {
        g.rotation.set(0, 0, 0);
        for (const m of g.children)
          if (m.userData.boltOrigin) {
            m.position.copy(m.userData.boltOrigin);
            m.rotation.set(0, 0, 0);
          } else if (id === "sdLid" || id === "radioClips") {
            m.position.set(0, 0, 0);
            m.rotation.set(0, 0, 0);
          }
      }
      g.updateMatrixWorld();
      if (state.macro ? id === "screen" : !focused || id === focused)
        fit.union(bounds.get(id).clone().applyMatrix4(basket?g.matrix:g.matrixWorld));
    }

    if (fit.isEmpty()) fit.setFromCenterAndSize(home, vec(100, 140, 45));
    const size = fit.getSize(new T.Vector3()), center = fit.getCenter(new T.Vector3());
    if(basket){
      // Smooth layout changes in local space, then rotate the pivot and model
      // together. A camera-space lerp would make the centre trail the orbit.
      if(!held)for(const axis of ['x','y','z'])pivotLocal[axis]=approach(pivotLocal[axis],center[axis]);
      projectedPivot.copy(pivotLocal).applyMatrix4(rig.matrixWorld);
      center.set(0,0,0);
      // Keep the lens fixed during a turn, including the edge-on view.
      size.x=Math.hypot(size.x,size.z);
      size.y=Math.hypot(size.y,size.z);
    }else {
      if(!held)for(const axis of ['x','y','z'])pivotLocal[axis]=approach(pivotLocal[axis],0);
      projectedPivot.copy(pivotLocal).applyMatrix4(rig.matrixWorld);
    }
    const card = a && state.selected && !state.macro ? host.querySelector(".part-card") : null;
    const browser = a && state.live ? host.querySelector(".studio-live") : null;
    const mobile = w < 610;
    const reserveX =
      browser && w > 720 ? browser.offsetWidth + 26 : card && !mobile ? card.offsetWidth + 26 : 0;
    const reserveY =
      browser && w <= 720
        ? browser.offsetHeight + 10
        : card && mobile
          ? Math.min(h * 0.6, card.offsetHeight + 12)
          : 0;
    const target = parts.get(state.selected);
    if (card && target?.visible && !state.isolate && !basket) {
      const pivot = bounds.get(state.selected).getCenter(new T.Vector3()).applyMatrix4(target.matrixWorld);
      // Bias the orbit toward the chosen piece without cropping the rest of
      // the assembly. A double-click dedicates the entire view to the piece.
      center.lerp(pivot, focused ? 1 : 0.24);
    }
    const titleSpace = a && !card && !browser && !state.macro && !state.removed.length ? h * 0.13 : 0;
    const padding = state.macro ? 1.22 : state.variant === "B" ? 1.12 : state.variant === "C" ? 1.045 : 1.28;
    const goal =
      (Math.max(0.005, (size.y * h) / Math.max(1, h - reserveY - titleSpace), (size.x * h) / (w - reserveX)) *
        padding *
        0.5) /
      zoom;
    if (!held) {
      half = approach(half, goal);
      eye.x = approach(eye.x, center.x + pan.x + (goal * reserveX) / h);
      eye.y = approach(eye.y, center.y + pan.y + (goal * (0.24 * titleSpace - reserveY)) / h);
    }
    camera.position.set(eye.x+projectedPivot.x, eye.y+projectedPivot.y, 1+Math.max(0,projectedPivot.z));
    camera.top = half;
    camera.bottom = -half;
    camera.right = (half * w) / h;
    camera.left = -camera.right;
    camera.updateProjectionMatrix();
    if(kits.draw(dt,camera))moving=true;
    // Rebuild the supersampled still only when the camera stops moving.
    sizeStudio(renderer, w, h, moving || drag?.d ? 0.5 : 1);
    if (drag?.layers && drag.d > 5) {
      // Convert screen travel to the rotated CAD coordinate system. Do not
      // refit the camera while the shopper is holding the component.
      const shift = new T.Vector3(drag.dx, -drag.dy, 0)
        .multiplyScalar((2 * half) / h)
        .applyQuaternion(rig.quaternion.clone().invert());
      for (const g of drag.layers) g.position.add(shift);
    }
    renderer.render(scene, camera);
    if (a) {
      const cube = host.parentElement.querySelector(".cube");
      if (cube) cube.style.transform = `rotateX(${-rig.rotation.x}rad) rotateY(${rig.rotation.y}rad)`;
      if (card && target?.visible) {
        const p = bounds
          .get(state.selected)
          .getCenter(new T.Vector3())
          .applyMatrix4(target.matrixWorld)
          .project(camera);
        const top = T.MathUtils.clamp(
          ((1 - p.y) * h) / 2 - card.offsetHeight / 2,
          12,
          Math.max(12, h - card.offsetHeight - 65),
        );
        card.style.setProperty("--card-top", `${top}px`);
        const line = host.querySelector(".connector");
        const x = ((1 + p.x) * w) / 2,
          y = ((1 - p.y) * h) / 2,
          end = w - card.offsetWidth - 15;
        const endY = T.MathUtils.clamp(y, top + 24, top + card.offsetHeight - 24);
        line.querySelector("path").setAttribute("d", `M${x} ${y} L${end - 24} ${endY} H${end}`);
        const dot = line.querySelector("circle");
        dot.setAttribute("cx", x);
        dot.setAttribute("cy", y);
      }
    }
    for (const pin of host.querySelectorAll("[data-anchor]")) {
      const id = pin.dataset.anchor,
        g = parts.get(id);
      const inside = head.includes(id) || battery.includes(id);
      pin.hidden = !a && (!g?.visible || state.macro || !!state.isolate || (inside && state.spread < 0.4));
      if (pin.hidden) continue;
      const loc = bounds.get(id).getCenter(new T.Vector3());
      if (a && id === "antenna") loc.y = bounds.get(id).max.y;
      else loc.z = bounds.get(id).max.z;
      if (id === "screen") loc.x = bounds.get(id).min.x;
      if (id === "sled" || id === "extra" || id === "board") loc.x = bounds.get(id).max.x;
      loc.applyMatrix4(g.matrixWorld).project(camera);
      const x = ((loc.x + 1) * w) / 2,
        y = ((1 - loc.y) * h) / 2;
      const fallback = a && (!g.visible || x < 24 || x > w - 52 || y < 45 || y > h - 30);
      pin.style.left = `${fallback ? (card && !mobile ? 152 : 32) : x}px`;
      pin.style.top = `${fallback ? 95 : y}px`;
      if (pin.classList.contains("leader")) {
        const flip = pin.classList.contains("left");
        const room = flip
          ? x + host.getBoundingClientRect().left
          : innerWidth - host.getBoundingClientRect().left - x;
        pin.style.setProperty("--reach", `${Math.max(8, room - 125)}px`);
      }
    }
    first = false;
    if (a && state.movingPart && !serviceMotion && !held) callbacks.settled(state.step);
    if (moving) invalidate();
    else previous = 0;
  }
  function hit(e) {
    const rect = canvas.getBoundingClientRect();
    pointer.set(
      ((e.clientX - rect.left) * 2) / rect.width - 1,
      1 - ((e.clientY - rect.top) * 2) / rect.height,
    );
    ray.setFromCamera(pointer, camera);
    return ray.intersectObjects(
      [...parts.values()].filter((p) => p.visible),
      true,
    )[0]?.object.parent.name;
  }
  function orbit(x, y) {
    turn += x;
    tilt = T.MathUtils.clamp(tilt + y, -1.57, 1.57);
    invalidate();
  }
  cameraGestures(canvas, {
    active: () => state?.variant === "A",
    hit,
    zoom: magnify,
    pick: (id) => callbacks.pick(state.macro ? "exit" : id),
    focus(id) {
      if (!state.macro) {
        callbacks.pick(id);
        resetZoom();
        focused = id;
        invalidate();
      }
    },
    orbit(x, y) {
      if (!state.macro) orbit(x, y);
    },
    press(id) {
      const large = state.cart?.large > 0 && !state.cart.shell;
      if (
        state.variant === "A" &&
        !state.isolate &&
        !state.macro &&
        !state.movingPart &&
        (removable.includes(id) || (large && id === "extra"))
      ) {
        const removed = serviceParts(state.removed, state.cart);
        const part =
          id === "extra" || (!removed.has("sled") && removed.has("cap") && battery.includes(id))
            ? "sled"
            : id;
        const refit = removed.has(part);
        const steps = plan(part, state.removed, state.cart);
        // Freeze the projected rail at grab time. An end-on axis has no
        // usable projection, so use a vertical pull rather than a noisy vector.
        const axis = new T.Vector3(...pullAxis(part, refit, large)).applyQuaternion(rig.quaternion);
        const projected = new T.Vector2(axis.x, -axis.y);
        const length = projected.length();
        if (length < axis.length() * 0.18) projected.set(0, refit ? -1 : 1);
        else projected.normalize();
        const pixels = (length * mm * host.clientHeight) / (2 * half);
        drag = {
          service: part,
          refit,
          blocked: steps[0] !== part,
          projected,
          range: T.MathUtils.clamp(pixels, 54, host.clientHeight * 0.36),
          distance: 0,
          d: 0,
        };
        return;
      }
      const module = battery.includes(id) ? "sled" : id;
      const detachable =
        state.variant === "B" &&
        state.spread > 0.4 &&
        !state.isolate &&
        !state.macro &&
        ["extra", "power", "sled"].includes(module);
      const layers = detachable ? (module === "sled" ? battery : [module]).map((k) => parts.get(k)) : null;
      drag = { d: 0, dx: 0, dy: 0, layers, module };
    },
    move(dx, dy, d) {
      if (!drag) return;
      drag.d = d;
      if (drag.service) {
        drag.distance += dx * drag.projected.x + dy * drag.projected.y;
        const fraction = T.MathUtils.clamp(drag.distance / drag.range, 0, 1);
        drag.commit = fraction >= 0.5;
        if (!drag.blocked) scrub(progress, drag.service, drag.refit, fraction);
        host.dataset.service = !drag.commit
          ? "Release to return"
          : drag.refit
            ? "Release to refit"
            : "Release to remove";
        canvas.style.cursor = "grabbing";
        invalidate();
      } else if (drag.layers && drag.d > 5) {
        drag.dx += dx;
        drag.dy += dy;
        canvas.style.cursor = "grabbing";
        host.dataset.pull = drag.module;
        invalidate();
      } else if (drag.d > 4 && !state.macro) orbit(dx * 0.009, dy * 0.009);
    },
    release(dropped) {
      if (drag?.service && drag.d > 4) previous = 0;
      if (dropped && drag?.service && drag.commit) callbacks.pull(drag.service);
      else if (
        dropped &&
        drag?.layers &&
        !drag.service &&
        Math.hypot(drag.dx, drag.dy) > Math.min(135, host.clientWidth * 0.26)
      )
        callbacks.detach(drag.module);
      drag = null;
      delete host.dataset.pull;
      delete host.dataset.service;
      invalidate();
    },
  });
  canvas.onkeydown = (e) => {
    const step = { ArrowLeft: [-0.2, 0], ArrowRight: [0.2, 0], ArrowUp: [0, -0.2], ArrowDown: [0, 0.2] }[
      e.key
    ];
    if (step) {
      e.preventDefault();
      e.stopPropagation();
      orbit(...step);
    }
    if (e.key === "Home") pose(state.macro ? "front" : "hero");
    if (e.key === "+" || e.key === "=") magnify(1.24);
    if (e.key === "-") magnify(1 / 1.24);
  };
  window.addEventListener("pagehide", (e) => {
    if (!e.persisted) {
      observer.disconnect();
      environment.dispose();
      renderer.dispose();
      display.dispose();
    }
  });
  return {
    attach,
    update,
    dimensions,
    pose,
    flash: ink.flash,
    zoom: magnify,
    palette,
  };
}
