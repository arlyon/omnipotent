// The demo host is a dedicated worker, not a service worker for the surrounding site.
self.onmessage = async () => {
  try {
    const response = await fetch('./bends.mjs');
    self.postMessage(response.ok ? await response.text() : null);
  } catch {
    self.postMessage(null);
  }
};
