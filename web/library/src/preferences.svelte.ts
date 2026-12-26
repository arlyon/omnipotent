const key = 'omnipotent:preferences';
function load() {
  try {
    const value = JSON.parse(localStorage.getItem(key) || '{}');
    return {
      offline: value.offline === true,
      images: value.images !== false,
      history: value.history === true,
      recent: value.history && Array.isArray(value.recent) ? value.recent.filter((s: unknown): s is string => typeof s === 'string').slice(0, 8) : [],
    };
  } catch { return { offline: false, images: true, history: false, recent: [] }; }
}
export const preferences = $state<{ offline: boolean; images: boolean; history: boolean; recent: string[] }>(load());

export function change(values: Partial<typeof preferences>) {
  Object.assign(preferences, values);
  if (!preferences.history) preferences.recent = [];
  try { localStorage.setItem(key, JSON.stringify(preferences)); return true; }
  catch { return false; }
}
