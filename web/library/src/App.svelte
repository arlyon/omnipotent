<script lang="ts">
  import { navigation, embedded, loadEmbedding } from '../../shared/device.ts';
  const {location, history} = navigation();
  import { onMount, tick } from 'svelte';
  import Button from './ui/Button.svelte';
  import Input from './ui/Input.svelte';
  import { search, readArticle, readMaps, readPreview, readStatus, type Bootstrap } from './api.ts';
  import { preferences, change } from './preferences.svelte.ts';
  const loadSettings = () => import('./Settings.svelte');
  import { connection, savedTitles } from './offline.svelte.ts';
  let saved = $state<Awaited<ReturnType<typeof savedTitles>>>();
  $effect(() => {
    if (connection.unavailable && page !== 'article') {
      void savedTitles().then(items => saved = items).catch(() => saved = []);
    }
  });
  const seed: Bootstrap | null = JSON.parse(document.getElementById('bootstrap')?.textContent || 'null');
  let status = $state(seed?.status);
  let catalog = $state(seed?.catalog);
  const wifi = $derived(status?.wifi);
  const battery = $derived(status?.battery);
  const percent = $derived(battery?.state === 'full' ? 100 : battery && 'percent' in battery ? battery.percent : undefined);
  let checked = $state(!!seed);
  let hostFailed = $state(false);
  let Reader = $state<typeof import('./ArticleReader.svelte').default>();
  import { modelBytes, type Reply, type Request } from './model-assets.ts';
  import { articleUrl, parseArticlePath } from './routes.ts';
  import { mapLink } from './geo.ts';

  type Hits = Awaited<ReturnType<typeof search>>['hits'];
  function pageFor(path: string) {
    if (path === '/map') return 'map';
    return parseArticlePath(path) ? 'article' : path === '/collections' || path === '/settings' ? 'library' : path === '/sources' ? 'sources' : 'search';
  }
  let page = $state<ReturnType<typeof pageFor>>(pageFor(location.pathname));
  let archives = $state<Awaited<ReturnType<typeof readMaps>>>();
  let MapView = $state<typeof import('./MapView.svelte').default>();
  let mapError = $state('');
  async function searchLibrary(title: string) {
    history.pushState({}, '', '/');
    await showRoute();
    query = title;
    await tick();
    document.querySelector<HTMLFormElement>('.search-form')?.requestSubmit();
  }
  import type { Overview } from './research.ts';
  let Chat = $state.raw<typeof import('./Chat.svelte')>();
  let sidebar = $state<ReturnType<typeof import('./Chat.svelte').default>>();
  let open = $state(false);
  let summary = $state<Overview>();
  let submitted = $state('');
  let chatError = $state('');
  async function loadChat() {
    chatError = '';
    try { Chat ??= await import('./Chat.svelte'); }
    catch (cause) { chatError = message(cause); }
    await tick();
  }
  async function toggleChat() { await loadChat(); if (Chat) open = !open; }
  async function summarize() { await loadChat(); sidebar?.summarize(); }
  let worker: Worker | undefined;
  let research: { resolve: (values: number[]) => void; reject: (error: Error) => void } | undefined;
  async function embed(text: string) {
    if (searching || research) throw new Error('Search is busy. Try again shortly.');
    enableBrowserSearch();
    if (!worker) throw new Error('Local search is unavailable.');
    const instance = worker;
    return new Promise<number[]>((resolve, reject) => {
      research = { resolve, reject };
      if (model === 'loading') pending = text;
      else instance.postMessage({ kind: 'embed', text } satisfies Request);
    });
  }
  let model = $state<'off' | 'loading' | 'ready'>('off');
  let backend = $state('');
  let progress = $state(0);
  let pending = '';
  const modelStatus = $derived(model === 'ready' ? `Local search · ${backend}` : progress < modelBytes ? `Loading search · ${Math.floor(progress / modelBytes * 100)}%` : 'Starting local search…');
  let articleRequest = 0;
  let articleError = $state('');
  let query = $state('');
  const destination = $derived(mapLink(query.trim()));
  let preview = $state(seed?.preview);
  const directory = $derived(!!preview?.management);
  let article = $state<Awaited<ReturnType<typeof readArticle>>>();
  let hits = $state<Hits>();
  let omitted = $state<string[]>([]);
  onMount(() => {
    const update = () => { if (currentPath !== location.pathname) void showRoute(); };
    window.addEventListener('popstate', update);
    update();
    if (connection.unavailable) return () => window.removeEventListener('popstate', update);
    let timer: ReturnType<typeof setInterval>;
    async function refreshStatus() {
      if (!directory || document.hidden || connection.unavailable) return;
      try { status = await readStatus(); } catch { /* Keep the last sample until the next refresh. */ }
    }
    function monitor() {
      if (!directory) return;
      timer = setInterval(refreshStatus, 60000);
      document.addEventListener('visibilitychange', refreshStatus);
    }
    if (seed) monitor();
    else void readPreview().then((info) => {
      preview = info;
      monitor();
      void refreshStatus();
    }).catch(() => { hostFailed = true; error = 'Could not reach the library. Reload to retry.'; }).finally(() => checked = true);
    return () => {
      clearInterval(timer);
      document.removeEventListener('visibilitychange', refreshStatus);
      window.removeEventListener('popstate', update);
      worker?.terminate();
    };
  });
  let searching = $state(false);
  let searchError = $state('');
  let error = $state('');
  const secure = isSecureContext && location.protocol !== 'file:';
  const message = (cause: unknown) => cause instanceof Error ? cause.message : 'Could not reach the device.';

  function stopLoading(reset = false) {
    if (!reset && model !== 'loading') return;
    research?.reject(new Error('Search model changed. Retry the search.'));
    research = undefined;
    worker?.terminate(); worker = undefined; model = 'off'; pending = ''; searching = false;
  }
  function enableBrowserSearch() {
    if (!secure || model !== 'off' || connection.unavailable) return;
    model = 'loading';
    progress = 0;
    searchError = '';
    const instance = new Worker(new URL('./embedding.worker.ts', import.meta.url), { type: 'module' });
    worker = instance;
    const fail = (reason: string) => {
      searching = false;
      pending = '';
      if (research) { research.reject(new Error(reason)); research = undefined; }
      else searchError = reason;
      if (model !== 'ready') { model = 'off'; instance.terminate(); worker = undefined; }
    };
    instance.onmessage = ({ data }: MessageEvent<Reply>) => {
      if (data.kind === 'progress') progress = data.loaded;
      else if (data.kind === 'ready') {
        model = 'ready'; backend = data.backend;
        if (pending) instance.postMessage({ kind: 'embed', text: pending } satisfies Request);
        pending = '';
      }
      else if (data.kind === 'vector') {
        if (research) { research.resolve(data.values); research = undefined; }
        else void fetchResults(data.values);
      }
      else fail(data.message);
    };
    instance.onerror = () => { model = 'off'; fail('Could not load local search.'); };
    loadEmbedding(instance, { kind: 'load', source: preferences.embedding } satisfies Request);
  }
  async function fetchResults(embedding: number[]) {
    try {
      const result = await search(embedding);
      hits = result.hits;
      omitted = result.omitted.map(item => item.bundle);
      if (!hits.length) warmup?.abort();
    }
    catch (cause) { warmup?.abort(); searchError = message(cause); }
    finally { searching = false; }
  }
  let warmup: AbortController | undefined;
  let started = $state(0);
  function submitSearch(event: SubmitEvent) {
    event.preventDefault();
    if (destination) {
      history.pushState({}, '', destination);
      void showRoute();
      return;
    }
    if (searching || research || !worker || !query.trim()) return;
    if (preferences.history) change({ recent: [query.trim(), ...preferences.recent.filter(s => s !== query.trim())].slice(0, 8) });
    searching = true;
    searchError = '';
    hits = undefined;
    summary = undefined;
    submitted = query.trim();
    started = performance.now();
    const controller = warmup = new AbortController();
    void loadChat().then(() => Chat?.preload(controller.signal));
    if (model === 'loading') pending = submitted;
    else worker.postMessage({ kind: 'embed', text: query.trim() } satisfies Request);
  }
  let currentPath = '';
  async function showRoute(from?: HTMLAnchorElement) {
    const request = ++articleRequest;
    article = undefined;
    articleError = '';
    const path = currentPath = location.pathname;
    const route = parseArticlePath(path);
    if (path !== '/') warmup?.abort();
    if (!from) page = pageFor(path);
    if (page === 'map' && !route && !connection.unavailable) {
      archives = undefined; mapError = '';
      try {
        const installed = await readMaps();
        if (request !== articleRequest) return;
        if (installed.length) MapView = (await import('./MapView.svelte')).default;
        if (request === articleRequest) archives = installed;
      } catch (cause) { if (request === articleRequest) mapError = message(cause); }
      return;
    }
    if (!route) {
      if (page === 'search') enableBrowserSearch();
      return;
    }
    try {
      const [result, component] = await Promise.all([readArticle(route), import('./ArticleReader.svelte')]);
      if (request !== articleRequest) return;
      const open = async () => {
        if (request !== articleRequest) return;
        page = 'article';
        Reader = component.default;
        article = result;
        await tick();
        document.getElementById('article-title')?.focus({ preventScroll: true });
        if (from) window.scrollTo(0, 0);
        if (location.hash) document.getElementById(result.anchor(location.hash.slice(1)))?.scrollIntoView();
      };
      if (from && document.startViewTransition && !matchMedia('(prefers-reduced-motion: reduce)').matches) {
        const excerpt = from.parentElement?.querySelector('p');
        from.style.viewTransitionName = 'article-title';
        if (excerpt) excerpt.style.viewTransitionName = 'article-lead';
        try { await document.startViewTransition(open).updateCallbackDone; }
        finally {
          from.style.viewTransitionName = '';
          if (excerpt) excerpt.style.viewTransitionName = '';
        }
      } else await open();
    } catch (cause) { if (request === articleRequest) { page = 'article'; articleError = message(cause); } }
  }
  function navigate(event: MouseEvent) {
    if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    if (!(event.currentTarget instanceof HTMLAnchorElement)) return;
    if (!embedded && event.currentTarget.hash && event.currentTarget.pathname === location.pathname) return;
    event.preventDefault();
    history.pushState({}, '', event.currentTarget.href);
    if (event.currentTarget.classList.contains('result-title')) void showRoute(event.currentTarget);
    else { window.scrollTo(0, 0); void showRoute(); }
  }

</script>

<header>
  <a class="brand" href="/" onclick={navigate} aria-label="Omnipotent home"><svg viewBox="0 0 32 32" aria-hidden="true"><path d="M4 25V7h6v12h5V7h6v12h5V7h2v18H4Z"/></svg>omnipotent<span>.</span></a>
  <nav aria-label="Library tools">
    <a href="/" onclick={navigate} aria-current={page === 'search' || page === 'article' ? 'page' : undefined}>{connection.unavailable ? 'Saved articles' : 'Search'}</a>
    {#if !connection.unavailable}<a href="/map" onclick={navigate} aria-current={page === 'map' ? 'page' : undefined}>Map</a>{/if}
    {#if connection.unavailable}
      <Button onclick={() => window.location.reload()}>Reconnect</Button>
    {:else if !checked || directory || hostFailed}
      <a href="/settings" onclick={navigate} aria-current={page === 'library' || page === 'sources' ? 'page' : undefined}>Settings</a>
      {#if wifi && wifi.state !== 'unsupported'}
        <a href="/settings#network" onclick={navigate} title={wifi.state === 'disconnected' ? 'Wi-Fi disconnected' : wifi.dbm == null ? 'Wi-Fi connected' : `Wi-Fi ${wifi.dbm} dBm`} aria-label="Wi-Fi settings"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M2 8a16 16 0 0 1 20 0M5 12a11 11 0 0 1 14 0m-11 4a6 6 0 0 1 8 0m-4 4h.01"/></svg></a>
      {/if}
      {#if percent !== undefined}
        <a href="/settings#power" onclick={navigate} aria-label={`Battery ${percent}%`} title={battery?.state ?? 'Battery'}><svg viewBox="0 0 24 24" aria-hidden="true"><rect x="1" y="6" width="19" height="12" rx="2"/><path d="M23 11v2"/><rect x="3" y="8" width={percent * .15} height="8" fill="currentColor" stroke="none"/></svg>{percent}%</a>
      {/if}
    {:else}
      <a href="/collections" onclick={navigate} aria-current={page === 'library' ? 'page' : undefined}>Collections</a>
    {/if}
    {#if secure && !connection.unavailable}<Button id="chat-toggle" aria-expanded={open} aria-controls={Chat ? 'chat-panel' : undefined} onclick={toggleChat}><svg viewBox="0 0 24 24" aria-hidden="true"><path stroke-linejoin="round" d="M5 4h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H9l-6 4V6a2 2 0 0 1 2-2Z"/></svg> Chat</Button>{/if}
  </nav>
</header>

{#if Chat}<Chat.default bind:this={sidebar} bind:open {article} {embed} {navigate} />{/if}
{#if chatError}<p role="alert">{chatError}</p>{/if}
{#if connection.unavailable}
  <p class="offline" role="status">Omnipotent is out of reach. You can still read articles saved in this browser.</p>
{/if}
{#if connection.unavailable && page !== 'article'}
  <section aria-labelledby="saved-heading">
    <h1 id="saved-heading">Saved articles</h1>
    {#if saved?.length}
      <ol class="rows">{#each saved as item}<li><a href={item.path} onclick={navigate}>{item.title}</a><small>Generation {item.generation}</small></li>{/each}</ol>
    {:else if saved}<p>Reconnect and open an article to keep a copy here.</p>{/if}
  </section>
{:else if page === 'map'}
  {#if mapError}<section><p role="alert">{mapError}</p><Button onclick={() => showRoute()}>Retry</Button></section>
  {:else if archives?.length && MapView}<MapView archives={archives.filter(item => !item.terrarium)} terrain={archives.filter(item => item.terrarium)} {searchLibrary} />
  {:else if archives}<section><h1>Offline maps</h1><p>No map collections installed.</p>{#if directory}<a href="/settings#collections" onclick={navigate}>Browse collections</a>{/if}</section>
  {:else}<section><p role="status">Opening maps…</p></section>{/if}
{:else if page === 'article'}
  <section class="article-page" aria-label="Article">
    {#if article && Reader}
      <Reader {article} {navigate} summarize={secure && !connection.unavailable ? summarize : undefined} />
    {:else if articleError}<p role="alert">{articleError}</p><Button onclick={() => showRoute()}>Retry</Button>
    {:else}<p role="status">Opening article…</p>{/if}
  </section>
{:else if page === 'search'}
  <section class="search-page" aria-labelledby="search-heading">
    <h1 id="search-heading">Search your library</h1>
    <form onsubmit={submitSearch} class="search-form">
      <label for="query" aria-label="Search query"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M17 17l5 5 M19 11a8 8 0 1 1-16 0 8 8 0 1 1 16 0"/></svg></label>
      <Input id="query" type="search" list={preferences.history ? 'recent' : undefined} autocomplete="off" bind:value={query} placeholder="Ask a question or find a topic" maxlength={256} required />
      {#if destination}
        <Button type="submit" class="primary" aria-label="Open coordinates on map"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20 10c0 6-8 12-8 12S4 16 4 10a8 8 0 1 1 16 0Z"/><circle cx="12" cy="10" r="3"/></svg></Button>
      {:else if model === 'off' && secure}
        <Button class="primary" onclick={enableBrowserSearch}>Retry</Button>
      {:else}
        <Button type="submit" class="primary" aria-label={searching ? 'Searching…' : 'Search'} disabled={searching || !secure || !query.trim()}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20 5v10H4m6-6-6 6 6 6"/></svg></Button>
      {/if}
    </form>
    <div class={['model-state', { ready: model === 'ready' && !searching && !destination }]} role="status">
      {#if destination}Open these coordinates on the map
      {:else if model !== 'off'}{searching && model === 'ready' ? 'Searching…' : modelStatus}{/if}
    </div>
    {#if preferences.history}<datalist id="recent">{#each preferences.recent as term}<option value={term}></option>{/each}</datalist>{/if}
    {#if !destination && !secure}<p>Browser search needs HTTPS or localhost.</p>{/if}
    {#if !destination && searchError}<p role="alert">{searchError}</p>{/if}
    {#if hits}
      {#if Chat && hits.length}<Chat.Overview {hits} {started} question={submitted} bind:summary follow={value => sidebar?.follow(value)} {navigate} />{/if}
      <h2 aria-live="polite">{hits.length ? `${hits.length} ${hits.length === 1 ? 'match' : 'matches'}` : omitted.length ? 'No matches in compatible collections' : 'No matches in this library'}</h2>
      {#if omitted.length}<p role="status">Skipped {omitted.join(', ')} because the search model doesn’t match. You can still read these collections.</p>
      {:else if !hits.length}<p>Try a broader topic or a different name.</p>{/if}
      {#if hits.length}
        <ol class="rows results">
          {#each hits as hit (`${hit.bundle}:${hit.generation}:${hit.row}`)}
            <li>
              {#if hit.title}
                <div><a class="result-title" href={articleUrl({ collection: hit.bundle, generation: hit.generation, document: hit.document })} onclick={navigate}>{hit.title}</a>{#if hit.excerpt}<p>{hit.excerpt}</p>{/if}</div>
              {:else}
                <strong>{hit.bundle}</strong><span>Generation {hit.generation} · Document {hit.document} · Bytes {hit.start}–{hit.end}</span>
              {/if}
            </li>
          {/each}
        </ol>
      {/if}
    {/if}
  </section>
{:else if !checked || hostFailed}
  <p role="status">{error || 'Opening library…'}</p>
{:else if directory && preview}
  {#await loadSettings()}
    <p role="status">Opening settings…</p>
  {:then module}
    <module.default {preview} {status} {stopLoading} searchBackend={model === 'ready' ? backend : ''} bind:catalog />
  {:catch}
    <p role="alert">Settings unavailable. Reconnect to the device and reload.</p>
  {/await}
{:else if preview}
  <section aria-labelledby="library-heading">
    <h1 id="library-heading">Collections</h1>
    {#if preview.articles !== undefined && preview.bytes !== undefined}
      <p class="lead">This is a read-only local collection.</p>
      <h2>{preview.title}</h2><p>{preview.articles.toLocaleString()} articles · {(preview.bytes / 1024 ** 3).toFixed(1)} GiB</p>
    {/if}
  </section>
{/if}

<style>
  :global(*) { box-sizing: border-box; }
  @font-face { font-family: Allo; src: url('/fonts/Allo-Regular.woff2'); font-display: swap; }
  @font-face { font-family: Allo; src: url('/fonts/Allo-SemiBold.woff2'); font-weight: 600; font-display: swap; }
  :global(body:has(> #app)) { --paper: oklch(98.5% .004 235); --ink: oklch(23% .009 40); --muted: oklch(46% .014 40); --accent: oklch(50% .19 31); }
  :global(body:has(> #app)), :global(#device-scroll) {
    --line: color-mix(in oklab, var(--ink) 19%, var(--paper));
    --field: color-mix(in oklab, var(--paper) 92%, white);
    --hover: color-mix(in oklab, var(--ink) 9%, var(--paper));
    --selected: color-mix(in oklab, var(--accent) 12%, var(--paper));
    margin: 0; background: var(--paper); color: var(--ink); font: 1rem/1.56 Allo, system-ui, sans-serif; }
  :global(::view-transition-group(article-title)), :global(::view-transition-group(article-lead)) { animation-duration: .24s; animation-timing-function: cubic-bezier(.18,.86,.24,1); }
  :global(#app a) { color: var(--accent); text-underline-offset: .22em; }
  :global(#app) { max-width: 69rem; margin: auto; padding: 0 clamp(1rem, 5vw, 3rem) 4rem; }
  header, .rows li { display: flex; align-items: baseline; justify-content: space-between; gap: .75rem 1.25rem; flex-wrap: wrap; }
  header { min-height: 5.5rem; align-items: center; border-bottom: 1px solid var(--line); }
  nav svg { width: 1.25rem; fill: none; stroke: currentColor; stroke-width: 1.65; stroke-linecap: round; }
  .brand { display: flex; align-items: center; color: inherit; font-size: 1.5rem; font-weight: 600; text-decoration: none; letter-spacing: -.065em; }
  .brand svg { width: 1.9rem; margin-right: .4rem; fill: var(--accent); }
  .brand span { color: var(--accent); }
  @media(max-width: 34rem) { header { flex-direction: column; align-items: start; padding-top: 1rem; gap: .2rem; } nav { width: 100%; } nav a:nth-child(4) { margin-left: auto; } }
  nav { display: flex; align-items: center; flex-wrap: wrap; gap: .15rem; }
  :global(#app) nav a, nav :global(#chat-toggle) { display: flex; gap: .35rem; align-items: center; min-height: 44px; color: var(--muted); text-decoration: none; padding: .5rem; font-size: .93rem; background: transparent; border: none; border-radius: .55rem; }
  :global(#app) nav a:hover, nav :global(#chat-toggle:hover) { color: var(--ink); background: var(--hover); }
  :global(#app) nav a[aria-current=page], nav :global(#chat-toggle[aria-expanded=true]) { color: var(--accent); background: var(--selected); font-weight: 600; }
  .offline { color: var(--muted); padding: 1rem 0; border-bottom: 1px solid var(--line); }
  section { padding-top: 2.5rem; }
  .search-page { max-width: 46rem; margin-inline: auto; padding-top: clamp(3rem, 9vw, 6rem); }
  h1, h2, p { margin: 0 0 .65rem; }
  h1 { font-size: 2.35rem; line-height: 1.13; letter-spacing: -.05em; }
  .search-page h1 { text-align: center; margin-bottom: 1.75rem; font-weight: 600; font-size: min(8vw, 2.625rem); }
  .search-form { display: flex; align-items: center; gap: .7rem; padding: .55rem .55rem .55rem 1.35rem; background: var(--field); border: 1px solid var(--line); border-radius: 3rem; box-shadow: 0 5px 20px #34220c0c; }
  .search-form:focus-within { border-color: var(--accent); box-shadow: 0 0 0 4px color-mix(in oklch, var(--accent) 12%, transparent); }
  .search-form svg { width: 1.4rem; fill: none; stroke: currentColor; stroke-width: 1.7; stroke-linecap: round; vertical-align: middle; }
  .search-form :global(button) { border-radius: 3rem; min-width: 3rem; height: 3rem; }
  :global(#app) .search-form :global(input:focus-visible) { outline: none; }
  .search-form:focus-within label { color: var(--accent); }
  .model-state { min-height: 1.9rem; padding: .45rem 1rem 0; text-align: right; color: var(--muted); font-size: .86rem; font-variant-numeric: tabular-nums; }
  .search-form:not(:hover,:focus-within) + .ready { opacity: 0; }
  @media(prefers-reduced-motion:no-preference) {
    .search-form { transition: box-shadow .2s, border-color .2s; }
    .model-state { transition: opacity .16s; }
    .results { animation: reveal .22s cubic-bezier(.22,1,.36,1); }
  }
  @keyframes reveal { from { opacity: 0; transform: translateY(5px); } }
  h2 { font-size: 1.1rem; margin-top: 2rem; }
  p { max-width: 65ch; }
  .lead { margin-bottom: 1.45rem; color: var(--muted); }
  :global(#app :focus-visible) { outline: 2px solid var(--accent); outline-offset: 3px; }
  .rows { list-style: none; margin: 0; padding: 0; }
  .rows li { border-top: 1px solid var(--line); padding: .75rem 0; overflow-wrap: anywhere; }
  .results { max-width: 45rem; }
  .results li { justify-content: start; padding-block: 1.15rem; }
  .result-title { display: inline-block; font: 600 1.28rem/1.3 Allo, sans-serif; text-decoration: none; }
  .result-title:hover { text-decoration: underline; }
  .results p { margin: .25rem 0 0; color: var(--muted); font-size: .95rem; }
  [role=alert] { color: color-mix(in oklab, oklch(55% .2 29) 50%, var(--ink)); }
</style>
