// Small, trusted ASCII fixture. Same wire layout as omnipotent-index/src/lexical/builder.rs.
// Here every document ID, token count and position delta fits in one varint byte.
const HEADER = 24, ENTRY = 28;
const encode = new TextEncoder(), decode = new TextDecoder();
export const words = text => text.toLowerCase().split(/[^\p{XID_Continue}\p{N}.+#-]+/u)
  .map(s => s.replace(/^[-_.]+|[-_.]+$/g, '')).filter(s => /[\p{L}\p{N}]/u.test(s));

export function pack(notes) {
  const lists = new Map();
  let total = 0;
  notes.forEach(({title, body}, id) => {
    const positions = new Map();
    let pos = 0, length = 0;
    for (const field of [title, body]) {
      pos++;
      for (const term of words(field)) {
        if (!positions.has(term)) positions.set(term, []);
        positions.get(term).push(++pos);
        length++;
      }
    }
    if (pos >= 128 || id >= 128) throw new RangeError('Sample exceeds one-byte varints');
    total += length;
    positions.set('\0' + title.trim().toLowerCase().replace(/\s+/g, ' '), [1]);
    for (const [term, offsets] of positions) {
      if (!lists.has(term)) lists.set(term, {key: encode.encode(term), posts: [], gaps: [], last: 0});
      const list = lists.get(term);
      list.posts.push(id - list.last, offsets.length, length, offsets.length);
      list.last = id;
      offsets.forEach((n, i) => list.gaps.push(n - (offsets[i - 1] ?? 0)));
    }
  });
  const sorted = [...lists.keys()].sort().map(term => lists.get(term));
  const size = field => sorted.reduce((n, list) => n + list[field].length, 0);
  let key = HEADER + ENTRY * (sorted.length + 1);
  let post = key + size('key'), pos = post + size('posts');
  const bytes = new Uint8Array(pos + size('gaps'));
  const view = new DataView(bytes.buffer);
  bytes.set(encode.encode('OMNILEX1'));
  view.setUint32(8, notes.length, true);
  view.setUint32(12, sorted.length, true);
  view.setBigUint64(16, BigInt(total), true);
  sorted.push({key: [], posts: [], gaps: []}); // terminal offsets
  sorted.forEach((list, i) => {
    const at = HEADER + i * ENTRY;
    view.setBigUint64(at, BigInt(key), true);
    view.setBigUint64(at + 8, BigInt(post), true);
    view.setBigUint64(at + 16, BigInt(pos), true);
    view.setUint32(at + 24, list.posts.length / 4, true);
    bytes.set(list.key, key); key += list.key.length;
    bytes.set(list.posts, post); post += list.posts.length;
    bytes.set(list.gaps, pos); pos += list.gaps.length;
  });
  return bytes;
}

// Single in-memory segment, plain keywords (implicit OR). Use one directory walk
// per distinct word; unlike the multi-segment Rust reader we already know local df.
export function reader(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const docs = view.getUint32(8, true), count = view.getUint32(12, true);
  const average = Number(view.getBigUint64(16, true)) / docs;
  const offset = at => Number(view.getBigUint64(at, true));
  const boundaries = [0, HEADER, offset(HEADER), offset(HEADER + 8), offset(HEADER + 16), bytes.length];

  function search(text) {
    const terms = [...new Set(words(text))];
    const steps = [], scores = new Map();
    let bytesRead = 0;
    for (const term of terms) {
      let lo = 0, hi = count;
      while (lo < hi) {
        const mid = (lo + hi) >>> 1, at = HEADER + mid * ENTRY;
        const key = offset(at), end = offset(at + ENTRY);
        const word = decode.decode(bytes.subarray(key, end));
        // Count the fields actually read, including repeated reads. Header is already mounted.
        bytesRead += 16 + end - key;
        const step = {lo, hi, mid, word, term, at, key, end};
        steps.push(step);
        if (word < term) lo = mid + 1;
        else if (word > term) hi = mid;
        else {
          const df = view.getUint32(at + 24, true);
          const idf = Math.log1p((docs - df + .5) / (df + .5));
          step.post = offset(at + 8);
          step.df = df;
          bytesRead += 12 + df * 3;
          let id = 0;
          for (let i = 0, p = step.post; i < df; i++, p += 4) {
            id += bytes[p];
            const tf = bytes[p + 1], length = bytes[p + 2];
            const score = idf * tf * 2.2 / (tf + 1.2 * (.25 + .75 * length / average));
            scores.set(id, (scores.get(id) ?? 0) + score);
          }
          break;
        }
      }
    }
    const hits = [...scores].map(([id, score]) => ({id, score}));
    hits.sort((a, b) => b.score - a.score || a.id - b.id);
    return {hits, terms, steps, bytesRead};
  }
  return {search, count, boundaries};
}
