import { components, removable } from "../../js/bench-state.mjs";
import { parts } from "./parts.mjs";

export function serviceParts(out, cart) {
  const removed = new Set(out);
  if (!cart.shell && !cart.large) removed.add("cap");
  if (!cart.battery) removed.add("sled");
  return removed;
}

// The card moves through the hinged retainer. A refit of its ancestor
// restores the card before the retainer closes, even after an extraction.
const requires = (id) => (id === "sdCard" ? ["sdLid"] : components[id][1]);
const dependents = new Map(
  removable.map((id) => [id, removable.filter((key) => requires(key).includes(id))]),
);

export function plan(id, out, cart) {
  const absent = serviceParts([], cart);
  const removed = new Set(out);
  const refit = id === null || removed.has(id);
  const steps = [];
  const visited = new Set();
  function visit(part) {
    if (visited.has(part) || !dependents.has(part)) return;
    visited.add(part);
    for (const prerequisite of refit ? dependents.get(part) : requires(part)) visit(prerequisite);
    if (!absent.has(part) && removed.has(part) === refit) steps.push(part);
  }
  if (id === null) [...out].reverse().forEach(visit);
  else visit(id);
  return steps;
}

export function nextOperation(id, out, cart) {
  if (!id) return null;
  const steps = plan(id, out, cart);
  if (!steps.length) return null;
  const verbs = {
    sdLid: ["Open", "Close"],
    sdCard: ["Lift out", "Insert"],
    antenna: ["Unscrew", "Refit"],
    sled: ["Extract", "Refit"],
  };
  const label = (verbs[id] ?? ["Remove", "Refit"])[Number(out.includes(id))];
  return { id, label, steps };
}

// A sequence is one history entry. The renderer acknowledges the final
// position of each step; no wall-clock timeout guesses when a mesh is seated.
export function service(s, getCart) {
  const undo = [],
    redo = [];
  let pending = [],
    serial = 0;
  function advance() {
    const part = pending.shift();
    s.movingPart = part ?? null;
    s.canUndo = !part && !!undo.length;
    s.canRedo = !part && !!redo.length;
    if (!part) return;
    const removed = new Set(s.removed);
    if (removed.has(part)) removed.delete(part);
    else removed.add(part);
    s.removed = [...removed];
    s.step = ++serial;
  }
  function run(steps, selection) {
    pending = [...steps];
    s.isolate = false;
    s.hidden = [];
    s.selected = selection;
    advance();
  }
  function change(id) {
    if (s.movingPart) return;
    const steps = plan(id, s.removed, getCart());
    if (!steps.length) return;
    undo.push(steps);
    redo.length = 0;
    run(steps, id);
  }
  function replay(from, to, reverse) {
    if (s.movingPart || !from.length) return;
    const steps = from.pop();
    to.push(steps);
    run(reverse ? [...steps].reverse() : steps, null);
  }
  return {
    change,
    undo: () => replay(undo, redo, true),
    redo: () => replay(redo, undo, false),
    settled(step) {
      if (s.movingPart && step === serial) advance();
    },
    reset() {
      ++serial;
      undo.length = redo.length = 0;
      s.removed = [];
      run([], null);
    },
  };
}
