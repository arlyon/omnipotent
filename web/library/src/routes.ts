export type ArticleRoute = { collection: string; generation: number; document: number };

export function articleUrl({ collection, generation, document }: ArticleRoute) {
  return `/collections/${encodeURIComponent(collection)}/${generation}/articles/${document}`;
}

export function parseArticlePath(path: string): ArticleRoute | undefined {
  const hit = /^\/collections\/([a-z][a-z0-9-]{0,63})\/([1-9]\d*)\/articles\/(0|[1-9]\d*)$/.exec(path);
  if (!hit) return;
  const generation = Number(hit[2]);
  const document = Number(hit[3]);
  if (!Number.isSafeInteger(generation) || document > 0xffffffff) return;
  return { collection: hit[1], generation, document };
}