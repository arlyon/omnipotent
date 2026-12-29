// Private Wrangler remote preview only. Never route this Worker to the public registry.
const chunk = /^chunks\/[a-f0-9]{64}$/;
const metadata = /^(?:index\.json|pages\/[a-f0-9]{64}\.json|collections\/[a-z][a-z0-9-]*\/releases\/[1-9][0-9]*\.json|objects\/sha256\/[a-f0-9]{2}\/[a-f0-9]{64}\.json)$/;
const immutable = 'public, max-age=31536000, immutable';
const status = code => new Response(null, {status:code});

export default {async fetch(request, env) {
  if (!env.SECRET || request.headers.get('Authorization') !== `Bearer ${env.SECRET}`) return status(403);
  const key = new URL(request.url).pathname.slice(1);
  if (!metadata.test(key) && !chunk.test(key)) return status(403);
  const bucket = env.BUCKET, path = env.PREFIX + key;
  if (request.method === 'HEAD' || (request.method === 'GET' && metadata.test(key))) {
    const obj = request.method === 'HEAD' ? await bucket.head(path) : await bucket.get(path);
    if (!obj) return status(404);
    return new Response(obj.body ?? null, {headers:{'Content-Length':String(obj.size), ETag:obj.httpEtag}});
  }
  if (request.method === 'POST' && chunk.test(key)) {
    // Only this invocation's private scratch object is replaceable. Never use
    // REST PUT to commit a registry key: it ignores HTTP write preconditions.
    const source = await bucket.get(env.PREFIX + 'staging/' + env.SLOT);
    if (!source) return status(409);
    const saved = await bucket.put(path, source.body, {
      sha256:key.slice(7), onlyIf:{etagDoesNotMatch:'*'},
      httpMetadata:{cacheControl:immutable, contentType:'application/octet-stream'}
    });
    return status(saved ? 200 : 412);
  }
  if (request.method !== 'PUT' || !metadata.test(key)) return status(405);
  const match = request.headers.get('If-Match');
  if (match ? key !== 'index.json' || !/^"[0-9a-f]{32}"$/.test(match) : request.headers.get('If-None-Match') !== '*') return status(428);
  const md5 = request.headers.get('X-Hex-MD5');
  if (!/^[a-f0-9]{32}$/.test(md5)) return status(400);
  const saved = await bucket.put(path, request.body, {
    md5, onlyIf:match ? {etagMatches:match.slice(1,-1)} : {etagDoesNotMatch:'*'},
    httpMetadata:{contentType:'application/json', cacheControl:key === 'index.json' ? 'no-store' : immutable}
  });
  return status(saved ? 200 : 412);
}};
