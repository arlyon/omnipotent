// Pointer capture keeps both fingers on the same canvas. After a pinch,
// lifting either finger cannot turn the remaining gesture into a part pick.
export function cameraGestures(canvas, { pick, hit, focus, orbit, zoom, press, move, release, active }) {
  const points = new Map();
  let pair,
    gesture = false,
    lastTap,
    trackpadUntil = 0;
  function measure() {
    const [a, b] = points.values();
    return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2, d: Math.max(2, Math.hypot(b.x - a.x, b.y - a.y)) };
  }
  canvas.onpointerdown = (e) => {
    if (e.button !== 0 || points.size >= 2) return;
    canvas.setPointerCapture(e.pointerId);
    points.set(e.pointerId, { x: e.clientX, y: e.clientY, d: 0 });
    if (points.size === 2) {
      gesture = true;
      pair = measure();
      lastTap = null;
      release();
    } else if (!gesture) press(hit(e));
  };
  canvas.onpointermove = (e) => {
    const p = points.get(e.pointerId);
    if (!p) {
      if (!points.size) canvas.style.cursor = hit(e) ? "pointer" : "grab";
      return;
    }
    const dx = e.clientX - p.x,
      dy = e.clientY - p.y;
    p.x = e.clientX;
    p.y = e.clientY;
    p.d += Math.hypot(dx, dy);
    if (gesture) {
      if (points.size !== 2) return;
      const next = measure();
      zoom(next.d / pair.d, next.x, next.y);
      orbit((next.x - pair.x) * 0.008, (next.y - pair.y) * 0.008);
      pair = next;
    } else if (p.d > 4) move(dx, dy, p.d);
  };
  function end(e) {
    const p = points.get(e.pointerId);
    if (!p) return;
    points.delete(e.pointerId);
    const finished = e.type === "pointerup" && !gesture;
    if (finished && p.d <= 4) {
      const id = hit(e);
      if (
        active() &&
        id &&
        id === lastTap?.id &&
        e.timeStamp - lastTap.time < 370 &&
        Math.hypot(p.x - lastTap.x, p.y - lastTap.y) < 18
      ) {
        focus(id);
        lastTap = null;
      } else {
        pick(id);
        lastTap = { ...p, id, time: e.timeStamp };
      }
    }
    release(finished && p.d > 4);
    if (!points.size) gesture = false;
  }
  canvas.onpointerup = canvas.onpointercancel = canvas.onlostpointercapture = end;
  canvas.addEventListener(
    "wheel",
    (e) => {
      if (!active()) return;
      e.preventDefault();
      // Browsers expose a two-finger scroll and a wheel through the same API.
      // Horizontal or fine pixel deltas mark a trackpad burst; pinch sets Ctrl.
      const pinch = e.ctrlKey || e.metaKey;
      if (!pinch && !e.deltaMode && (e.deltaX || Math.abs(e.deltaY) < 32)) trackpadUntil = e.timeStamp + 180;
      if (!pinch && e.timeStamp < trackpadUntil) orbit(e.deltaX * 0.006, e.deltaY * 0.006);
      else zoom(Math.exp(-e.deltaY * (pinch ? 0.012 : e.deltaMode ? 0.06 : 0.002)), e.clientX, e.clientY);
    },
    { passive: false },
  );
}
