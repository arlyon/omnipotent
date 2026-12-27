import { finishes } from './bench-labels.mjs';

export const field = new URLSearchParams(location.search).get('variant') === 'field';
export function preferredFinish(name) {
  if (Object.hasOwn(finishes, name)) return name;
  try { name = localStorage.getItem('omnipotent.finish'); } catch { /* Private browsing */ }
  return Object.hasOwn(finishes, name) ? name : 'Original';
}

export function applyFinish(name) {
  const root = document.documentElement;
  root.dataset.variant = field ? 'field' : 'studio';
  root.dataset.finish = name;
  const [primary, secondary] = finishes[name];
  root.style.setProperty('--shell', primary);
  root.style.setProperty('--trim', secondary);
  try { localStorage.setItem('omnipotent.finish', name); } catch { /* Links still carry the finish. */ }
}
