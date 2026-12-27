const key = 'omnipotent:preferences';
function load() {
  try {
    const value = JSON.parse(localStorage.getItem(key) || '{}');
    return {
      embedding: typeof value.embedding === 'string' ? value.embedding : '',
      chat: typeof value.chat === 'string' ? value.chat : '',
      offline: value.offline === true,
      images: value.images !== false,
      history: value.history === true,
      recent: value.history && Array.isArray(value.recent) ? value.recent.filter((s: unknown): s is string => typeof s === 'string').slice(0, 8) : [],
    };
  } catch { return { embedding: '', chat: '', offline: false, images: true, history: false, recent: [] }; }
}
export const preferences = $state<{ embedding: string; chat: string; offline: boolean; images: boolean; history: boolean; recent: string[] }>(load());
export const inference = $state({ backend: '', busy: false });

export function change(values: Partial<typeof preferences>) {
  Object.assign(preferences, values);
  if (!preferences.history) preferences.recent = [];
  try { localStorage.setItem(key, JSON.stringify(preferences)); return true; }
  catch { return false; }
}
