import { catalogue, sources } from '../examples.mjs';

export const titles = catalogue(sources);

// A title is a way into the diagram, not a file identity. Keep the original
// listings visible when switched off so a missing route can be restored.
export function trace(id, enabled) {
  const listings = titles.get(id);
  const visible = listings.filter(({ source }) => enabled.has(source));
  const sharedFile = listings.length > 1 && listings.every(({ release }) =>
    release.sha256 === listings[0].release.sha256);
  return { listings, visible, sharedFile };
}
