// Central's deployment, not a client protocol. Public URLs stay identical to
// a static registry. No upstream address or bucket key comes from a query.
const cors = {
  'Access-Control-Allow-Origin': '*',
  'Access-Control-Allow-Methods': 'GET, HEAD, OPTIONS',
  'Access-Control-Allow-Headers': 'Range, If-None-Match, If-Range',
  'Access-Control-Expose-Headers': 'Content-Range, Content-Length, Accept-Ranges, ETag',
};
const immutable = 'public, max-age=31536000, immutable';
const missing = status => new Response(null, {status, headers: cors});
const matches = (request, etag) => request.headers.get('If-None-Match')?.split(',').some(value =>
  value.trim() === '*' || (etag && value.trim().replace(/^W\//, '') === etag));

function range(header, size) {
  if (!header) return [0, size - 1];
  const parts = /^bytes=(\d*)-(\d*)$/.exec(header);
  if (!parts || !(parts[1] || parts[2])) return null;
  const start = parts[1] ? Number(parts[1]) : Math.max(0, size - Number(parts[2]));
  const end = parts[1] && parts[2] ? Math.min(size - 1, Number(parts[2])) : size - 1;
  return start <= end ? [start, end] : null;
}

// R2's public development hostname is rate limited. Use a native binding
// there; other S3 providers expose a fixed, cacheable HTTPS read endpoint.
function reader(env, index) {
  if (env.BUCKET && env.ORIGIN) throw new Error('Ambiguous registry origin');
  if (env.BUCKET) return async (key, slice) => {
    const result = await env.BUCKET.get(key.slice(1), slice ? {range: slice} : {});
    if (!result) return missing(404);
    const headers = new Headers({ETag: result.httpEtag, 'Content-Length': String(result.size)});
    if (slice) {
      const {offset, length} = result.range;
      headers.set('Content-Length', String(length));
      headers.set('Content-Range', `bytes ${offset}-${offset+length-1}/${result.size}`);
    }
    return new Response(result.body, {headers, status: slice ? 206 : 200});
  };
  const origin = new URL(env.ORIGIN);
  if (origin.protocol !== 'https:' || origin.search || origin.hash) throw new Error('Invalid registry origin');
  return (key, slice) => {
    const headers = new Headers({'Accept-Encoding': 'identity'});
    if (slice) headers.set('Range', `bytes=${slice.offset}-${slice.offset+slice.length-1}`);
    return fetch(origin.href.replace(/\/$/, '') + key, {
      headers, redirect: 'manual', ...(index ? {cache: 'no-store'} : {cf: {cacheEverything: true}}),
    });
  };
}

async function serve(request, env) {
  const path = new URL(request.url).pathname;
  const index = path === '/index.json';
  const metadata = index || /^\/pages\/[a-f0-9]{64}\.json$/.test(path) ||
    /^\/collections\/[a-z][a-z0-9-]{0,63}\/releases\/[1-9]\d*\.json$/.test(path);
  const object = /^\/objects\/sha256\/([a-f0-9]{2})\/(\1[a-f0-9]{62})$/.exec(path);
  if (!metadata && !object) return missing(404);
  if (request.method === 'OPTIONS') return missing(204);
  if (!['GET', 'HEAD'].includes(request.method)) return missing(405);
  const read = reader(env, index);
  const response = await read(metadata ? path : path + '.json');
  if (response.status !== 200) {
    await response.body?.cancel();
    return missing(response.status === 404 ? 404 : 502);
  }
  const etag = metadata ? response.headers.get('ETag') : `"${object[2]}"`;
  const headers = new Headers({...cors, 'Cache-Control': index ? 'no-store' : immutable});
  if (etag) headers.set('ETag', etag);
  if (matches(request, etag)) {
    await response.body?.cancel();
    return new Response(null, {status: 304, headers});
  }
  const head = request.method === 'HEAD';
  if (metadata) {
    headers.set('Content-Type', 'application/json');
    const length = response.headers.get('Content-Length');
    if (length) headers.set('Content-Length', length);
    if (head) await response.body?.cancel();
    return new Response(head ? null : response.body, {headers});
  }

  const {bytes, chunkBytes, chunks} = await response.json();
  if (![bytes, chunkBytes].every(n => Number.isSafeInteger(n) && n > 0) ||
      !Array.isArray(chunks) || chunks.length !== Math.ceil(bytes / chunkBytes) ||
      !chunks.every(part => typeof part === 'string' && /^[a-f0-9]{64}$/.test(part))) return missing(502);
  headers.set('Content-Type', 'application/octet-stream');
  headers.set('Accept-Ranges', 'bytes');
  const validator = request.headers.get('If-Range');
  const requested = !validator || validator === etag ? request.headers.get('Range') : null;
  const interval = range(requested, bytes);
  if (!interval) {
    headers.set('Content-Range', `bytes */${bytes}`);
    return new Response(null, {status: 416, headers});
  }
  const [start, end] = interval;
  const length = end - start + 1;
  headers.set('Content-Length', String(length));
  if (requested) headers.set('Content-Range', `bytes ${start}-${end}/${bytes}`);
  const init = {status: requested ? 206 : 200, headers};
  if (head) return new Response(null, init);

  async function part(i) {
    const base = i * chunkBytes;
    const size = Math.min(chunkBytes, bytes - base);
    const lo = Math.max(start - base, 0), hi = Math.min(end - base, size - 1);
    const slice = lo !== 0 || hi !== size - 1;
    const result = await read(`/chunks/${chunks[i]}`, slice ? {offset: lo, length: hi-lo+1} : null);
    if (result.status !== (slice ? 206 : 200) || !result.body ||
        Number(result.headers.get('Content-Length')) !== hi - lo + 1 ||
        (slice && result.headers.get('Content-Range') !== `bytes ${lo}-${hi}/${size}`)) {
      await result.body?.cancel();
      throw new Error('Invalid registry chunk response');
    }
    return result.body;
  }
  // Validate the first fetch before committing headers. A later failure must
  // terminate the stream, not append an error document to a signed object.
  let i = Math.floor(start / chunkBytes);
  const last = Math.floor(end / chunkBytes);
  const first = await part(i);
  const {readable, writable} = new FixedLengthStream(length);
  async function forward() {
    let stream = first;
    while (i < last) {
      await stream.pipeTo(writable, {preventClose: true});
      stream = await part(++i);
    }
    await stream.pipeTo(writable);
  }
  forward().catch(error => {
    console.error('Registry stream aborted', object[2], i, error.name);
    return writable.abort(error);
  });
  return new Response(readable, init);
}

export default {
  async fetch(request, env) {
    try { return await serve(request, env); }
    catch (error) {
      console.error('Registry origin error', error.name);
      return missing(502);
    }
  },
};
