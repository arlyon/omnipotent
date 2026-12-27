import test from "node:test";
import assert from "node:assert/strict";
import { plan, service } from "./assembly.mjs";
const cart = { shell: 1, battery: 1 };

test("removal walks the rails and interlocks, excluding unpurchased pieces", () => {
  assert.deepEqual(plan("cell1", [], cart), ["cap", "sled", "cover", "cell1"]);
  assert.deepEqual(plan("cell1", [], { shell: 0, battery: 1 }), ["sled", "cover", "cell1"]);
  assert.deepEqual(plan("board", [], { shell: 0, battery: 0 }), ["board"]);
  assert.deepEqual(plan("cap", [], { shell: 0, battery: 1 }), []);
  assert.deepEqual(plan("sdCard", [], cart), ["cap", "sled", "sdLid", "sdCard"]);
});
test("refit visits removed descendants before their parent, ignoring unrelated parts", () => {
  const out = ["antenna", "cap", "sled", "cover", "cell1", "cell3", "sdLid", "sdCard"];
  assert.deepEqual(plan("cover", out, cart), ["cell1", "cell3", "cover"]);
  assert.deepEqual(plan("cap", out, cart), ["cell1", "cell3", "cover", "sdCard", "sdLid", "sled", "cap"]);
  assert.deepEqual(plan("cap", ["cap", "board"], { ...cart, battery: 0 }), ["board", "cap"]);
});
test("each rendered acknowledgement releases one step; undo/redo reverse the full operation", () => {
  const state = { removed: ["antenna"] };
  const graph = service(state, () => cart);
  function finish() {
    const steps = [];
    while (state.movingPart) {
      steps.push(state.movingPart);
      graph.settled(state.step);
    }
    return steps;
  }
  graph.change("cell2");
  assert.deepEqual(state.removed, ["antenna", "cap"]);
  graph.change("antenna");
  graph.undo();
  graph.settled(state.step - 1);
  assert.deepEqual(state.removed, ["antenna", "cap"]);
  assert.deepEqual(finish(), ["cap", "sled", "cover", "cell2"]);
  graph.change("cap");
  assert.deepEqual(finish(), ["cell2", "cover", "sled", "cap"]);
  assert.deepEqual(state.removed, ["antenna"]);
  graph.undo();
  assert.deepEqual(finish(), ["cap", "sled", "cover", "cell2"]);
  graph.redo();
  assert.deepEqual(finish(), ["cell2", "cover", "sled", "cap"]);
  graph.change(null);
  finish();
  assert.deepEqual(state.removed, []);
  graph.undo();
  finish();
  assert.deepEqual(state.removed, ["antenna"]);
});
test("reset cancels the queue and invalidates stale render callbacks", () => {
  const state = { removed: [] };
  const graph = service(state, () => cart);
  graph.change("sdCard");
  const old = state.step;
  graph.reset();
  graph.change("board");
  graph.settled(old);
  assert.equal(state.movingPart, "cap");
});
