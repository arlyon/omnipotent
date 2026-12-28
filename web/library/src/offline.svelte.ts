import type { ArticleResponse } from './api.ts';
import { articleUrl, parseArticlePath, type ArticleRoute } from './routes.ts';

export const connection = $state({ unavailable: document.documentElement.hasAttribute('data-offline') });
export const articleCache = 'omnipotent-articles-v1';
const limit = 20;

// Separate from the worker's shell cache: the first article may open before
// worker installation finishes. Only store structured, generation-scoped data.
export async function remember(route: ArticleRoute, data: ArticleResponse, title: string) {
  const cache = await caches.open(articleCache);
  const path = articleUrl(route);
  await cache.put(path, new Response(JSON.stringify(data), {
    headers: { 'Content-Type': 'application/json', 'X-Article-Title': encodeURIComponent(title) },
  }));
  const entries = await cache.keys();
  for (const key of entries.slice(0, -limit)) await cache.delete(key);
}

export async function savedArticle(route: ArticleRoute): Promise<ArticleResponse | undefined> {
  const response = await caches.match(articleUrl(route), { cacheName: articleCache });
  return response?.json();
}

export async function savedTitles() {
  const cache = await caches.open(articleCache);
  const items = [];
  for (const key of [...await cache.keys()].reverse()) {
    if (!key.url.startsWith(`${location.origin}/`)) continue;
    const path = key.url.slice(location.origin.length);
    const route = parseArticlePath(path);
    const title = (await cache.match(key))?.headers.get('X-Article-Title');
    if (!route || !title) continue;
    try { items.push({ path, title: decodeURIComponent(title), generation: route.generation }); }
    catch { /* A malformed local entry must not hide other saved articles. */ }
  }
  return items;
}

export function clearArticles() { return caches.delete(articleCache); }
