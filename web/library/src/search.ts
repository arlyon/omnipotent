export function parseEmbedding(input: string): number[] {
  let value: unknown;
  try { value = JSON.parse(input); } catch { throw new Error('Paste a JSON array of 256 integers.'); }
  if (!Array.isArray(value) || value.length !== 256 || !value.every((v) => Number.isInteger(v) && v >= -127 && v <= 127) || value.every((v) => v === 0)) {
    throw new Error('Use 256 integers from −127 to 127, with at least one nonzero value.');
  }
  return value;
}
