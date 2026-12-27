import { components } from "/js/bench-state.mjs";
import { cartridge, head } from "/js/assembly.mjs";

const clamp = (x) => Math.max(0, Math.min(1, x));
const lerp = (a, b, t) => a + (b - a) * clamp(t);
const smooth = (x) => x * x * (3 - 2 * x);
const unsmooth = (x) => 0.5 - Math.sin(Math.asin(1 - 2 * clamp(x)) / 3);
const unlocked = (id) => (id === "cap" || id === "cover" ? 0.3 : 0);
const clearAt = (id) =>
  id === "antenna"
    ? 0.75
    : ["sdLid", "radioClips", "board", "contacts"].includes(id)
      ? 1
      : lerp(unlocked(id), 1, 0.45);
const railLength = (large) => -components.sled[2][1] + (large ? 80 : 0);

// Progress is the shared animation clock. The hand controls the mechanical
// part of the stroke; on release the motor continues along the parking path.
export function pullAxis(id, refit, large) {
  const [, , exit, park] = components[id];
  if (refit && park.some(Boolean)) return park.map((v) => -v);
  const axis =
    {
      sled: [0, -railLength(large), 0],
      sdLid: [0, 14, 0],
      radioClips: [0, 0, 22],
      antenna: [0, 17, 0],
      board: park,
      contacts: park,
    }[id] ?? exit;
  return refit ? axis.map((v) => -v) : axis;
}
export function scrub(progress, id, refit, amount) {
  const start = refit ? 1 : 0;
  const end = refit ? 0 : clearAt(id);
  progress[id] = unsmooth(lerp(start, end, amount));
}

export function advanceTravel(progress, removed, dt, held) {
  const travel = {};
  let moving = false;
  for (const id of Object.keys(components)) {
    const goal = Number(removed.includes(id));
    const prev = progress[id] ?? 0;
    const delta = dt / (id === "antenna" ? 1050 : 650);
    if (id !== held) {
      progress[id] = prev < goal ? Math.min(goal, prev + delta) : Math.max(goal, prev - delta);
      if (progress[id] !== goal) moving = true;
    }
    travel[id] = smooth(progress[id] ?? 0);
  }
  return { travel, moving };
}

// The horizontal stroke starts only once the tallest part of the cartridge
// has cleared the mouth. Reverse the exact same path for insertion.
export function carriage(t, large) {
  const clear = clearAt("sled");
  return [
    components.sled[3][0] * clamp((t - clear) / 0.3),
    -railLength(large) * clamp(Math.min(t / clear, (1 - t) / 0.25)),
  ];
}

export function positionPart(group, travel, large) {
  const id = group.name,
    t = travel[id] || 0;
  const [, , exit, park] = components[id] ?? [];
  let x = 0,
    y = 0,
    z = 0;
  if (id === "antenna") {
    const angle = Math.min(1, t / 0.6) * 12 * Math.PI;
    group.rotation.y = angle;
    x = 22 * (Math.cos(angle) - 1) + park[0] * clamp((t - 0.75) * 4);
    z = 22 * Math.sin(angle);
    y = t < 0.6 ? t * 7 : t < 0.75 ? lerp(4.2, 17, (t - 0.6) / 0.15) : lerp(17, 0, (t - 0.75) * 4);
  } else if (exit && id !== "sled") {
    const u = clamp((t - unlocked(id)) / (clearAt(id) - unlocked(id)));
    const axis = clearAt(id) === 1 ? park : exit;
    const lateral = clamp((t - clearAt(id)) / 0.32);
    // Keep the part lifted until it is safely outside the socket or panel.
    [x, y, z] = axis.map((v, i) => (v === 0 ? park[i] * lateral : lerp(v * u, park[i], (t - 0.77) / 0.23)));
  }
  if (id === "cap" && large) y -= 80;
  if (cartridge.includes(id) || id === "extra") {
    const [sx, sy] = carriage(travel.sled || 0, large);
    if (id === "extra") y -= 80;
    x += sx;
    y += sy;
    if (head.includes(id) && id !== "board") y += (travel.board || 0) * components.board[3][1];
    if (id === "sdCard") {
      const away = clamp((t - clearAt(id)) / 0.32);
      x -= sx * away;
      y -= (sy + (travel.board || 0) * components.board[3][1]) * clamp((t - 0.77) / 0.23);
    }
  }
  group.position.set(x * 0.001, y * 0.001, z * 0.001);
  for (const mesh of group.children) {
    if (id === "sdLid") {
      const angle = (t * 105 * Math.PI) / 180,
        [px, py] = mesh.userData.pivot;
      mesh.rotation.z = angle;
      mesh.position.set(
        px * (1 - Math.cos(angle)) + py * Math.sin(angle),
        py * (1 - Math.cos(angle)) - px * Math.sin(angle),
        0,
      );
    } else if (id === "radioClips") mesh.position.z = (mesh.name === "radioClipFront" ? 1 : -1) * 0.022 * t;
    else if (mesh.userData.boltOrigin) {
      const axis = id === "cap" ? "y" : "z",
        release = clamp(t / unlocked(id));
      mesh.position.copy(mesh.userData.boltOrigin);
      mesh.position[axis] += release * (id === "cap" ? -0.01 : 0.009);
      mesh.rotation[axis] = release * 4 * Math.PI;
    }
  }
}
