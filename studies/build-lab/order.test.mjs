import test from "node:test";
import assert from "node:assert/strict";
import { initialCart, estimate, receipt, revise, writeCart, orderText } from "./order.mjs";
const fresh = () => initialCart(new URLSearchParams());
test("all groups sum from individual prices, including optional labour", () => {
  const cart = fresh();
  assert.equal(estimate(cart), 229);
  assert.equal(estimate(revise(cart, "labour", 0)), 196);
  for (const r of receipt(cart))
    assert.equal(
      r.lines.reduce((sum, l) => sum + l.amount, 0),
      r.amount,
    );
});
test("only the mainboard is required; zero cards round-trip through the share URL", () => {
  const bare = revise(revise(fresh(), "shell", 0), "battery", 0);
  assert.equal(estimate(bare), 130);
  assert.equal(revise(bare, "board", 0), bare);
  const empty = revise(bare, "sd128", 0);
  assert.equal(estimate(empty), 112);
  const q = new URLSearchParams();
  writeCart(q, empty);
  assert.deepEqual(initialCart(q), empty);
  assert.ok(!receipt(empty).some((row) => row.size));
  assert.deepEqual(revise(empty, "sd128", 1), bare);
  assert.equal(revise(bare, "battery", -1), bare);
  assert.equal(revise(bare, "usb", 1.1), bare);
});
test("card capacities can coexist and merge without losing units", () => {
  const cart = revise(fresh(), "sd512", 2);
  assert.equal(estimate(cart), 325);
  assert.equal(revise(cart, "sd128", 0).sd128, 0);
  const next = revise(cart, "sd512", 2, "sd128");
  assert.equal(next.sd512, 0);
  assert.equal(next.sd128, 3);
  assert.equal(estimate(next), 265);
});
test("spares and both shell sizes survive sharing and agree with inquiry", () => {
  let cart = fresh();
  for (const key of ["board", "shell", "large", "sd1024", "battery", "usb"]) cart = revise(cart, key, 11);
  const q = new URLSearchParams();
  writeCart(q, cart);
  assert.deepEqual(initialCart(q), cart);
  assert.equal(estimate(cart), 11 * (79 + 59 + 71 + 85 + 40 + 25) + 18 + 33);
  const text = orderText(receipt(cart));
  assert.match(text, /Large shell × 11 — \$781/);
  assert.match(text, /1 TB × 11 — \$935/);
  assert.match(text, /Left cell × 11 — \$77/);
});
