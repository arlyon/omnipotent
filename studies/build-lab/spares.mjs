import * as T from "three";
import { head, battery } from "/js/assembly.mjs";
import { cardCount } from "./order.mjs";

export function spareColumns(cart) {
  const tall = !cart.shell && !!cart.large;
  return [
    ["battery", cart.battery - (tall ? 2 : 1)],
    ["shell", cart.shell - (tall ? 0 : 1)],
    ["large", cart.large - (tall ? 1 : 0)],
    ["board", cart.board - 1],
    ["power", cart.usb],
    ["sdCard", cardCount(cart) - 1],
  ].filter(([, qty]) => qty > 0);
}

const caseParts = ["shell", "screen", "antenna", "cap"];
const gutter = 0.01;
const rowGap = 0.002; // 2 mm of clear space between successive tilted silhouettes.

// Rotating an axis-aligned box introduces empty corners around the antenna.
// Measure the actual vertical extrema once for each model and orientation.
function verticalEdges(column, angle) {
  const c = Math.cos(angle),
    s = Math.sin(angle);
  let low = Infinity,
    high = -Infinity;
  for (const mesh of column.children) {
    const positions = mesh.geometry.attributes.position;
    const rest = mesh.userData.rest.elements;
    const offset = c * rest[13] - s * rest[14];
    for (let i = 0; i < positions.count; i++) {
      const y = c * positions.getY(i) - s * positions.getZ(i) + offset;
      low = Math.min(low, y);
      high = Math.max(high, y);
    }
  }
  return { low, high };
}
const tiltX = (angle) => new T.Matrix4().makeRotationX(angle);
const spring = (value) => ({ value, velocity: 0 });
// Exact damped motion, in seconds. Retargeting keeps velocity, even if a
// second purchase arrives before the first has finished landing.
function advance(s, target, dt, decay, frequency) {
  if (dt !== Infinity) {
    const x = s.value - target,
      v = s.velocity;
    if (!x && !v) return false;
    const envelope = Math.exp(-decay * dt),
      c = Math.cos(frequency * dt),
      k = Math.sin(frequency * dt) / frequency;
    s.value = target + envelope * (x * c + (v + decay * x) * k);
    s.velocity = envelope * (v * c - (decay * v + (decay * decay + frequency * frequency) * x) * k);
    if (Math.abs(s.value - target) > 0.000008 || Math.abs(s.velocity) > 0.00016) return true;
  }
  s.value = target;
  s.velocity = 0;
  return false;
}
function disposeInstances(node) {
  node.traverse((child) => {
    if (child.isInstancedMesh) child.dispose();
  });
}

export function layoutKits(rig, parts, bounds) {
  const edges = new Map();
  const housing = parts.get("shell");
  const standard = housing.children.map((m) => m.geometry);
  const long = standard.map((src) => {
    const copy = src.clone(),
      pos = copy.attributes.position;
    // One more 80 mm sled pitch below the display. Concept geometry only.
    for (let i = 0; i < pos.count; i++) if (pos.getY(i) < 0.007) pos.setY(i, pos.getY(i) - 0.08);
    copy.computeBoundingBox();
    copy.computeBoundingSphere();
    return copy;
  });
  const shellBox = bounds.get("shell").clone();
  const shelf = new T.Group(),
    extent = new T.Box3();
  shelf.name = "basket";
  rig.add(shelf);
  let previous = "",
    dirty = true,
    oldCart = null;
  const fitted = new Map(),
    exits = [];
  function transition(before, cart, layout) {
    const exit = new T.Group();
    exit.name = "departing";
    const quantities = new Map(layout);
    // Snapshot the bottom rows at their actual pose, outside the camera fit.
    for (const column of [...shelf.children]) {
      const keep = quantities.get(column.name.slice(6)) ?? 0;
      if (keep >= column.userData.count) continue;
      for (const item of column.children) {
        item.instanceMatrix.array.copyWithin(0, keep * 16);
        item.count -= keep;
        item.instanceMatrix.needsUpdate = true;
      }
      exit.add(column);
    }
    function change(ids, was, is) {
      if (!was && is) fitted.set(ids[0], { ids, rise: spring(null) });
      if (was && !is) {
        fitted.delete(ids[0]);
        for (const id of ids) exit.add(parts.get(id).clone());
      }
    }
    change(caseParts, before.shell || before.large, cart.shell || cart.large);
    change(battery, before.battery, cart.battery);
    change(["sdCard"], cardCount(before), cardCount(cart));
    if (!cart.shell && cart.large && !before.shell && before.large)
      change(["extra"], before.battery >= 2, cart.battery >= 2);
    if (exit.children.length) {
      rig.add(exit);
      exits.push({ exit, elapsed: 0 });
    }
  }
  function update(state) {
    const cart = state.cart;
    const tall = !!cart?.large && !cart.shell;
    const visible = cart && !state.macro && !state.isolate;
    const layout = visible ? spareColumns(cart) : [];
    const hasShell = !!(cart?.shell || cart?.large);
    const key = JSON.stringify([!!visible, tall, hasShell, layout, cart?.battery, cart && cardCount(cart)]);
    const before = oldCart;
    oldCart = visible ? cart : null;
    if (previous === key) return;
    previous = key;
    dirty = true;
    const animate = !!(visible && before);
    const old = new Map(shelf.children.map((col) => [col.name, col]));
    if (animate) transition(before, cart, layout);
    else fitted.clear();
    bounds.get("shell").copy(shellBox);
    if (tall) bounds.get("shell").min.y -= 0.08;
    housing.children.forEach((m, i) => (m.geometry = tall ? long[i] : standard[i]));
    disposeInstances(shelf);
    shelf.clear();
    extent.makeEmpty();
    const top = hasShell ? bounds.get("antenna").max.y : bounds.get("lora").max.y;
    let left = shellBox.max.x + gutter;
    for (const [kind, qty] of layout) {
      const column = new T.Group();
      column.name = `spare-${kind}`;
      const prior = old.get(column.name)?.userData;
      const ids =
        kind === "shell" || kind === "large"
          ? caseParts
          : kind === "board"
            ? head.filter((id) => id !== "sdCard")
            : kind === "battery"
              ? ["extra"]
              : [kind];
      // The USB carrier is mirrored, so its local tilt reverses.
      const upright = ["board", "sdCard", "power"].includes(kind) ? Math.PI / 2 : 0;
      const angle = upright + (qty > 1 ? ((kind === "power" ? 1 : -1) * Math.PI) / 4 : 0);
      if (kind === "power") column.scale.z = -1;
      const box = new T.Box3();
      // Bound GPU allocation to distinguishable rows, never the order.
      const count = Math.min(qty, Math.ceil(screen.height * devicePixelRatio));
      for (const id of ids) {
        for (const [i, mesh] of parts.get(id).children.entries()) {
          if (kind === "battery" && mesh.userData.source === "cover") continue;
          const geometry = id === "shell" ? (kind === "large" ? long : standard)[i] : mesh.geometry;
          const item = new T.InstancedMesh(geometry, mesh.material, count);
          item.frustumCulled = false;
          const rest = new T.Matrix4();
          if (mesh.userData.boltOrigin) rest.setPosition(mesh.userData.boltOrigin);
          if (id === "cap" && kind === "large") rest.elements[13] -= 0.08;
          item.userData.rest = rest;
          box.union(geometry.boundingBox.clone().applyMatrix4(rest));
          column.add(item);
        }
      }
      const rotation = tiltX(angle);
      const size = box.clone().applyMatrix4(rotation).getSize(new T.Vector3());
      const key = `${kind}:${angle}`;
      if (!edges.has(key)) edges.set(key, verticalEdges(column, angle));
      const { low, high } = edges.get(key);
      size.y = high - low;
      const pitch = size.y + rowGap;
      const center = box.getCenter(new T.Vector3());
      const targetX = left - box.min.x,
        targetY = top - high + center.clone().applyMatrix4(rotation).y;
      extent.expandByPoint(new T.Vector3(left, top - size.y - (count - 1) * pitch, -size.z / 2));
      extent.expandByPoint(new T.Vector3(left + size.x, top, size.z / 2));
      left += size.x + gutter;
      const added = animate ? Math.max(0, count - (prior?.count ?? 0)) : 0;
      const rows = Array.from(
        { length: count },
        (_, index) =>
          prior?.rows[index - added] ?? {
            offset: spring(index * pitch),
            rise: spring(index < added ? null : 0),
          },
      );
      column.userData = {
        count,
        angle,
        box,
        center,
        rows,
        pitch,
        targetX,
        targetY,
        x: prior?.x ?? spring(targetX),
        y: prior?.y ?? spring(targetY),
        tilt: prior?.tilt ?? spring(angle),
      };
      shelf.add(column);
    }
  }
  function draw(ms, camera) {
    if (!dirty && !exits.length) return false;
    // A shader compile or missed frame must not skip the entire movement.
    const dt = ms === Infinity ? Infinity : Math.min(ms, 50) / 1000;
    dirty = false;
    const up = new T.Vector3(0, 1, 0).applyQuaternion(rig.quaternion.clone().invert());
    const ceiling = camera.position.y + camera.top,
      floor = camera.position.y + camera.bottom;
    for (let i = exits.length - 1; i >= 0; i--) {
      const entry = exits[i];
      entry.elapsed += dt;
      if (entry.elapsed >= 0.32) {
        rig.remove(entry.exit);
        disposeInstances(entry.exit);
        exits.splice(i, 1);
        continue;
      }
      entry.high ??= new T.Box3().setFromObject(entry.exit).max.y;
      const t = entry.elapsed / 0.32;
      entry.exit.position
        .copy(up)
        .multiplyScalar(Math.min(0, floor - entry.high - 0.012) * t * (0.35 + 0.65 * t));
    }
    const move = (s, target, decay = 17, frequency = 15) => {
      if (advance(s, target, dt, decay, frequency)) dirty = true;
    };
    for (const [key, { ids, rise }] of fitted) {
      if (rise.value === null) {
        const box = new T.Box3();
        for (const id of ids) box.union(bounds.get(id).clone().applyMatrix4(parts.get(id).matrixWorld));
        rise.value = Math.max(0, ceiling - box.min.y + 0.004);
      }
      move(rise, 0, 14, 11);
      for (const id of ids) parts.get(id).position.addScaledVector(up, rise.value);
      if (!rise.value && !rise.velocity) fitted.delete(key);
    }
    for (const column of shelf.children) {
      const { x, y, tilt, angle, targetX, targetY, center, rows, box, pitch } = column.userData;
      move(x, targetX);
      move(y, targetY);
      move(tilt, angle, 15, 16);
      // Rotate around the part centre, not the assembly's distant CAD origin.
      const rotation = tiltX(tilt.value);
      const pivot = center.clone().applyMatrix4(rotation);
      column.position.set(x.value, y.value - pivot.y, -pivot.z * column.scale.z);
      for (const [index, row] of rows.entries()) {
        // Make room ahead of the incoming piece; let the landing settle last.
        move(row.offset, index * pitch, 19, 15);
        if (row.rise.value === null) {
          column.updateMatrixWorld();
          const bottom = box
            .clone()
            .applyMatrix4(new T.Matrix4().multiplyMatrices(column.matrixWorld, rotation)).min.y;
          row.rise.value = Math.max(0, ceiling - bottom + row.offset.value * up.y + 0.004);
        }
        move(row.rise, 0, 14, 11);
      }
      const transform = new T.Matrix4();
      for (const item of column.children) {
        const base = new T.Matrix4().multiplyMatrices(rotation, item.userData.rest);
        for (let row = 0; row < rows.length; row++) {
          transform.copy(base);
          const { offset, rise } = rows[row];
          transform.elements[12] += up.x * rise.value;
          transform.elements[13] += up.y * rise.value - offset.value;
          transform.elements[14] += up.z * rise.value * column.scale.z;
          item.setMatrixAt(row, transform);
        }
        item.instanceMatrix.needsUpdate = true;
      }
    }
    return dirty || exits.length > 0;
  }
  return { update, draw, shelf, extent };
}
