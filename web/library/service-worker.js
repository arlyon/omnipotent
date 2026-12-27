// config is generated from this production build by pwa.mjs.
const prefix = 'omnipotent-shell-';
const version = prefix + config.version;

self.addEventListener('install', event => event.waitUntil((async () => {
  // Keep the current worker active until the complete replacement is ready
  // and its existing clients have closed. Limit concurrent TLS work on S31.
  const cache = await caches.open(version);
  for (const path of config.assets) {
    if (config.lazy?.includes(path)) continue;
    const response = await fetch(path, { cache: 'no-cache', redirect: 'error' });
    if (!response.ok || response.headers.get('content-type')?.includes('text/html')) {
      throw new Error(`Missing shell asset: ${path}`);
    }
    await cache.put(path, response);
  }
})()));

self.addEventListener('activate', event => event.waitUntil((async () => {
  for (const key of await caches.keys()) {
    if (key.startsWith(prefix) && key !== version) await caches.delete(key);
  }
  await self.clients.claim();
})()));

async function navigate(request) {
  try {
    // A phone can have internet access but no route to the library.
    return await fetch(request, { signal: AbortSignal.timeout(5000) });
  } catch {
    return new Response(config.shell, { headers: {
      'Content-Type': 'text/html; charset=utf-8', 'Cache-Control': 'no-store',
      'X-Frame-Options': 'DENY', 'Referrer-Policy': 'no-referrer',
      'Cross-Origin-Opener-Policy': 'same-origin', 'Cross-Origin-Embedder-Policy': 'credentialless',
    } });
  }
}

self.addEventListener('fetch', event => {
  const request = event.request;
  if (request.method !== 'GET') return;
  let url;
  try { url = new URL(request.url); } catch { return; }
  if (url.origin !== self.location.origin) return;
  if (request.mode === 'navigate' && /^\/(?:index\.html|map|settings|sources|collections(?:\/[a-z][a-z0-9-]{0,63}\/[1-9]\d*\/articles\/\d+)?)?$/.test(url.pathname)) {
    event.respondWith(navigate(request));
  } else if (!url.search && config.assets.includes(url.pathname)) {
    // Match the exact install key. Vite varies by Origin and a module load
    // carries different headers than the worker's same-origin precache fetch.
    event.respondWith((async () => {
      const cache = await caches.open(version);
      const hit = await cache.match(url.pathname);
      if (hit) return hit;
      const response = await fetch(request);
      if (response.ok && config.lazy?.includes(url.pathname) && !response.headers.get('content-type')?.includes('text/html')) {
        await cache.put(url.pathname, response.clone()).catch(() => {});
      }
      return response;
    })());
  }
});
