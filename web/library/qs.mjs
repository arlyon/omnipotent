// feTS uses repeat-style query strings. The library API uses JSON and paths;
// keep flat query parameters browser-native and reject unsupported nested forms.
export function stringify(values) {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(values)) {
    for (const item of Array.isArray(value) ? value : [value]) {
      if (item === undefined) continue;
      if (item !== null && typeof item === 'object') throw new TypeError('Nested query parameters are not supported');
      params.append(key, item ?? '');
    }
  }
  return params.toString();
}
export { default as parse } from 'qs/lib/parse.js';
export { default as formats } from 'qs/lib/formats.js';
