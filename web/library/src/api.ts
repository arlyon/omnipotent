import { createClient, type NormalizeOAS, type OASInput, type OASOutput } from 'fets';
import type spec from './openapi.ts';
import { deviceFetch, embedded } from '../../shared/device.ts';
import type { ArticleRoute } from './routes.ts';
import { connection, remember, savedArticle } from './offline.svelte.ts';

type Api = NormalizeOAS<typeof spec>;
export type ArticleResponse = OASOutput<Api, '/resources/{collection}/{generation}/{id}', 'get', '200'>;
export type Bootstrap = OASOutput<Api, '/bootstrap', 'get', '200'>;
export type LibraryAction = OASInput<Api, '/library', 'post', 'json'>;

const api = createClient<Api>({
  endpoint: location.origin,
  async fetchFn(url, init) {
    try { return await deviceFetch(url, init); }
    catch (error) {
      // A single dropped TLS connection is not evidence the board is gone.
      // Probe a read-only endpoint; never replay an ambiguous mutation.
      if (!embedded && !init?.signal?.aborted) {
        try { await fetch('/preview', { mode: 'same-origin', redirect: 'error', signal: AbortSignal.timeout(4000) }); }
        catch { connection.unavailable = true; }
      }
      throw error;
    }
  },
  globalParams: {
    // API responses already specify no-store. Setting it on requests adds two
    // cache headers, exceeding Nanofish's 16-header limit on browser POSTs.
    mode: 'same-origin', redirect: 'error',
  },
});

async function body<T>(response: { ok: true; json(): Promise<T> } | { ok: false; status: number; json(): Promise<unknown> }) {
  if (!response.ok) {
    switch (response.status) {
      case 403: {
        const detail = await response.json().catch(() => null);
        const reason = detail && typeof detail === 'object' && 'error' in detail ? detail.error : null;
        if (reason === 'Signature') throw new Error('The index signature is invalid or the publisher key changed.');
        throw new Error(`HTTP 403: ${typeof reason === 'string' ? reason : 'The server denied this request.'}`);
      }
      case 409: throw new Error('The device is busy or the selection conflicts with its current state.');
      case 507: throw new Error('Not enough free space to stage this download.');
      case 503: throw new Error('No compatible collection is available, or this operation is unsupported.');
      default: throw new Error(`Device returned HTTP ${response.status}.`);
    }
  }
  return response.json();
}

export async function search(embedding: number[]) {
  return body(await api['/search'].post({ json: { embedding } }));
}

export async function readMaps() {
  return body(await api['/maps'].get());
}

export async function readPreview() {
  return body(await api['/preview'].get());
}

export async function readArticle(route: ArticleRoute) {
  const { articleView } = await import('./reader.ts');
  if (!connection.unavailable) {
    const response = await api['/resources/{collection}/{generation}/{id}'].get({
      params: { collection: route.collection, generation: route.generation, id: route.document },
    }).catch(error => {
      if (!connection.unavailable) throw error;
    });
    if (response) {
      // An authoritative 404 or other server error must never serve stale data.
      if (response.status === 404) throw new Error('Article not found in this collection generation.');
      const data = await body(response);
      const view = articleView(data, route);
      if ('caches' in window) await remember(route, data, view.title).catch(error => console.warn('Article not saved:', error));
      return view;
    }
  }
  const saved = await savedArticle(route).catch(() => undefined);
  if (!saved) throw new Error('This article is not saved on this device. Reconnect to the library to open it.');
  return articleView(saved, route);
}

export async function readStatus() {
  return body(await api['/status'].get());
}

export async function readUsage(signal: AbortSignal) {
  return body(await api['/library/usage'].get({ signal }));
}

export type Member = OASInput<Api, '/library/plan', 'post', 'json'>[number];
export async function planInstall(members: Member[]) {
  return body(await api['/library/plan'].post({json: members}));
}
export async function exportPack(pack: OASInput<Api, '/library/pack', 'post', 'json'>) {
  return body(await api['/library/pack'].post({json: pack}));
}
export async function discover(filter: Omit<OASInput<Api, '/library/search', 'post', 'json'>, 'page'>, signal: AbortSignal, pages:number) {
  const matches:Member[]=[];
  for(let page=0;page<pages;page++) matches.push(...await body(await api['/library/search'].post({json:{...filter,page},signal})));
  return matches;
}

export async function libraryState(action?: LibraryAction) {
  const library = api['/library'];
  const state=await body(action ? await library.post({ json: action }) : await library.get());
  for(let position=1;position<state.pages;position++) {
    const page=await body(await api['/library/pages/{position}'].get({params:{position}}));
    if(page.pages!==state.pages || JSON.stringify(page.sources)!==JSON.stringify(state.sources)) throw new Error('Catalogue changed. Refresh and retry.');
    state.available.push(...page.available);
  }
  return state;
}
