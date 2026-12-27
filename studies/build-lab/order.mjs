import { sizes } from "../sections/catalogue.mjs";
import { parts } from "./parts.mjs";

// Preliminary USD amounts, not supplier quotes. Each physical part belongs
// to exactly one purchased group, including the three individual cells.
const shell = { shell: 24, cap: 5, screen: 22, antenna: 8 };
const board = {
  board: 49,
  sdLid: 2,
  lora: 14,
  radioClips: 2,
  radioPort: 3,
  displayPort: 3,
  jack: 3,
  coax: 3,
};
const battery = { sled: 12, cover: 4, cell1: 7, cell2: 7, cell3: 7, contacts: 3 };
const cardPrices = { 32: 8, 64: 12, 128: 18, 256: 28, 512: 48, 1024: 85 };
export const cards = sizes.map((size) => ({
  id: `sd${size}`,
  name: "microSD",
  size: size === 1024 ? "1 TB" : `${size} GB`,
  items: { sdCard: cardPrices[size] },
}));
export const products = [
  { id: "shell", name: "Standard shell", items: shell },
  { id: "large", name: "Large shell", items: { ...shell, shell: 36 } },
  { id: "board", name: "Mainboard", items: board },
  ...cards,
  { id: "battery", name: "Battery sled", items: battery },
  { id: "usb", name: "USB-C circuit", items: { power: 25 } },
  { id: "labour", name: "Assembly & testing", items: { labour: 33 } },
].map((group) => ({ ...group, unit: Object.values(group.items).reduce((sum, n) => sum + n, 0) }));
const defaults = { shell: 1, board: 1, sd128: 1, battery: 1, labour: 1 };
export const cardCount = (cart) => cards.reduce((n, card) => n + cart[card.id], 0);
export function initialCart(query) {
  const cart = Object.fromEntries(
    products.map(({ id }) => {
      const n = Number(query.get(id) ?? defaults[id] ?? 0);
      return [id, Number.isSafeInteger(n) && n >= 0 ? n : (defaults[id] ?? 0)];
    }),
  );
  if (!cart.board) cart.board = 1;
  return Number.isSafeInteger(estimate(cart)) ? cart : initialCart(new URLSearchParams());
}
export function writeCart(query, cart) {
  for (const { id } of products) {
    if (cart[id] === (defaults[id] ?? 0)) query.delete(id);
    else query.set(id, cart[id]);
  }
}
export const estimate = (cart) => products.reduce((total, { id, unit }) => total + cart[id] * unit, 0);
export function receipt(cart) {
  return products
    .filter((p) => cart[p.id])
    .map((p) => {
      const qty = cart[p.id];
      const lines = Object.entries(p.items).map(([id, unit]) => ({
        id,
        unit,
        name: parts[id]?.[0] ?? p.name,
        amount: unit * qty,
      }));
      const minimum = p.id === "board" ? 1 : 0;
      return {
        ...p,
        qty,
        minimum,
        lines,
        amount: qty * p.unit,
        label: p.size ? `${p.name} · ${p.size}` : p.name,
      };
    });
}
export function revise(cart, id, qty, replacement) {
  const group = products.find((p) => p.id === id);
  if (!group || !Number.isSafeInteger(qty) || qty < 0) return cart;
  const next = { ...cart, [id]: qty };
  if (replacement) {
    if (!group.size || !cards.some((p) => p.id === replacement) || replacement === id) return cart;
    next[replacement] += qty;
    next[id] = 0;
  }
  if (!next.board || !Number.isSafeInteger(estimate(next))) return cart;
  return next;
}
export function orderText(rows) {
  return rows
    .map((row) =>
      [
        `${row.label} × ${row.qty} — $${row.amount}`,
        ...(row.lines.length > 1
          ? row.lines.map((line) => `  ${line.name} × ${row.qty} — $${line.amount}`)
          : []),
      ].join("\n"),
    )
    .join("\n");
}
