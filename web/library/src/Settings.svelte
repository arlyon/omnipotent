<script lang="ts">
  import { navigation, embedded, central } from '../../shared/device.ts';
  const {location, history} = navigation();
  import { onMount, tick } from 'svelte';
  import { libraryState, readUsage, type Bootstrap, type LibraryAction, type readPreview, type readStatus } from './api.ts';
  import { modelPath } from './model-assets.ts';
  import { preferences, change } from './preferences.svelte.ts';
  import { clearArticles } from './offline.svelte.ts';
  let articlesCleared = $state(false);
  import Button from './ui/Button.svelte';
  import Input from './ui/Input.svelte';
  import Switch from './ui/Switch.svelte';

  let { preview, status, stopLoading, searchBackend, catalog = $bindable(), hosting = $bindable() }: {
    catalog: Bootstrap['catalog'] | undefined;
    hosting: Bootstrap['hosting'] | undefined;
    preview: NonNullable<Awaited<ReturnType<typeof readPreview>>>;
    status: Awaited<ReturnType<typeof readStatus>> | undefined;
    stopLoading: (reset?: boolean) => void;
    searchBackend: string;
  } = $props();
  const sections = [
    ['storage','Storage','M3 13h18l-3-9H6l-3 9v6a1 1 0 0 0 1 1h16a1 1 0 0 0 1-1v-6M6 16.5h1m3 0h1'],
    ['collections','Collections','M4 4h4v16H4zM11 4v16m3-15 4-1 4 15-4 1z'],
    ['sources','Sources','M9 15l6-6M7 11l-2 2a4.3 4.3 0 0 0 6 6l2-2M11 7l2-2a4.3 4.3 0 0 1 6 6l-2 2'],
    ['model','Models','M17 17l5 5M19 11a8 8 0 1 1-16 0 8 8 0 1 1 16 0'],
    ['power','Power','M3 6h15q2 0 2 2v8q0 2-2 2H3q-2 0-2-2V8q0-2 2-2Zm20 5v2M5 10v4m3-4v4m3-4v4m3-4v4'],
    ['network','Network','M2 8a16 16 0 0 1 20 0M5 12a11 11 0 0 1 14 0m-11 4a6 6 0 0 1 8 0m-4 4h.01'],
    ['preferences','Preferences','M3 7h4m4 0h10M3 17h10m4 0h4M7 7a2 2 0 1 0 4 0 2 2 0 1 0-4 0m6 10a2 2 0 1 0 4 0 2 2 0 1 0-4 0'],
  ];
  const battery = $derived(status?.battery.state === 'unsupported' ? undefined : status?.battery);
  const wifi = $derived(status?.wifi.state === 'unsupported' ? undefined : status?.wifi);
  const links = $derived(sections.filter(([id]) => id === 'power' ? battery : id === 'network' ? wifi : true));
  let active = $state('storage');
  let saving = $state(false);
  let loading = $state(false);
  let requestId = 0;
  let refreshing = $state('');
  let browsing = $state(false);
  let list: HTMLDivElement;
  type Release = Bootstrap['catalog']['installed'][number]['release'];
  type Offer = Bootstrap['catalog']['available'][number];
  let url = $state('');
  let error = $state('');
  let Models = $state<typeof import('./Models.svelte').default>();
  let modelError = $state('');
  let editor = $state('');
  let timer: ReturnType<typeof setTimeout>;
  let closed = false;
  const busy = $derived(loading || !!catalog?.busy);
  const transfer = $derived(catalog?.transfer);
  let completed = $state('');
  let requested: Release | undefined;
  let usage = $state<Awaited<ReturnType<typeof readUsage>>>();
  const phaseNames = { downloading:'Downloading', verifying:'Verifying', activating:'Activating', pausing:'Pausing', cancelling:'Cancelling' };
  const extent = $derived(catalog?.largest ?? catalog?.free ?? 0);
  const available = $derived(catalog?.available.filter((item, i, all) => {
    const same = (other: Pick<typeof item, 'publisher' | 'release'>) => other.release.id === item.release.id && other.publisher === item.publisher;
    return !all.some((other, j) => same(other) && (other.release.generation > item.release.generation ||
      (other.release.generation === item.release.generation && j < i))) &&
      !catalog?.installed.some(other => same(other) && other.release.generation >= item.release.generation);
  }) ?? []);
  const installed = $derived(catalog?.installed ?? []);
  const local = $derived(catalog?.visible && preview.title && preview.articles !== undefined && preview.bytes !== undefined);
  const offers = $derived(available.filter(item => !installed.some(i => i.publisher === item.publisher && i.release.id === item.release.id)));
  const downloads = $derived(offers.filter(item => item.staged != null || item.release.id === transfer?.id));
  const choices = $derived(offers.filter(item => !downloads.includes(item)));
  const unlisted = $derived(transfer && ![...available, ...installed].some(i => i.release.id === transfer?.id));
  function title(release: Release) {
    const name = release.summary?.title;
    return name && name !== release.id ? name : displayName(release.id);
  }
  function collectionName(id: string, generation?: number) {
    const item = [...installed, ...available].find(i => i.release.id === id &&
      (generation === undefined || i.release.generation === generation));
    return item ? title(item.release) : displayName(id);
  }
  function details(release: Release) {
    const kind = release.summary?.kind.trim().replace(/[-_]+/g, ' ').replace(/^./u, c => c.toUpperCase());
    return [kind, `Generation ${release.generation}`].filter(Boolean).join(' · ');
  }
  function symbol(release: Release) {
    if (release.summary?.kind === 'map') return 'M3 5l6-2 6 2 6-2v16l-6 2-6-2-6 2zM9 3v16m6-14v16';
    if (release.summary?.kind === 'model') return 'M12 2l9 5v10l-9 5-9-5V7zM3 7l9 5 9-5m-9 5v10';
    return sections[1][2];
  }
  let expanded = $state<string[]>([]);
  function displayName(id: string) {
    if (id === 'uk-map') return 'United Kingdom · Map';
    if (id === 'uk-terrain') return 'United Kingdom · Terrain';
    const region = /^(.+)-(map|terrain)$/.exec(id);
    if (region) return `${region[1]} · ${region[2]}`.replaceAll('-', ' ').replace(/\b\w/g, c => c.toUpperCase());
    return id === 'wikipedia-en-flash-20mb' ? 'English Wikipedia · 20 MB edition' : id;
  }
  function size(n: number, precision = 1) {
    if (n < 1024) return `${n} B`;
    if (n < 1024 ** 2) return `${+(n / 1024).toFixed(1)} KiB`;
    const unit = n >= 1024 ** 4 ? 4 : n >= 1024 ** 3 ? 3 : 2;
    return `${+(n / 1024 ** unit).toFixed(precision)} ${['MiB','GiB','TiB'][unit - 2]}`;
  }
  let usageFailed = $state(false);
  // A progress poll does not change the mounted generations. Avoid re-reading
  // every directory until the set of files actually changes.
  const snapshot = $derived(catalog && JSON.stringify([catalog.visible, catalog.installed.map(i => i.release.sha256)]));
  $effect(() => {
    if (!snapshot) return;
    const controller = new AbortController();
    usage = undefined;
    usageFailed = false;
    void readUsage(controller.signal).then(result => {
      if (!controller.signal.aborted) usage = result;
    }).catch(() => { if (!controller.signal.aborted) usageFailed = true; });
    return () => controller.abort();
  });
  const inspected = $derived((usage?.bundles ?? []).filter(bundle => {
    const same = (other: { id?: string; generation?: number; bytes?: number }) =>
      bundle.id === other.id && bundle.generation === other.generation && bundle.bytes === other.bytes;
    return (catalog?.visible && same(preview)) || catalog?.installed.some(i => same(i.release));
  }));
  const files = $derived([
    ...(catalog?.visible && preview.id && preview.bytes != null ? [{ id:preview.id, title:preview.title ?? preview.id, bytes:preview.bytes }] : []),
    ...installed.map(({release}) => ({ id:release.id, title:title(release), bytes:release.bytes })),
  ]);
  function indexBytes({ sections:s }: typeof inspected[number]) {
    return s.routing + s.codebooks + s.codes + s.vectors + s.norms;
  }
  const total = $derived(catalog?.flash?.total ?? catalog?.capacity ?? 0);
  const used = $derived(Math.max(0, total - (catalog?.free ?? 0)));
  const collections = $derived(files.reduce((n, file) => n + file.bytes, 0));
  const indexes = $derived(inspected.reduce((n, file) => n + indexBytes(file), 0));
  const overhead = $derived(inspected.reduce((n, {sections:s}) => n + s.directory + s.mappings + s.dictionary, 0));
  const storage = $derived([
    { label:'Collections', bytes:collections - indexes - overhead, color:'var(--accent)' },
    { label:'Search indexes', bytes:indexes, color:'oklch(52% .09 181)' },
    { label:'Other', bytes:used - collections + overhead, color:'oklch(54% .035 254)' },
  ].filter(item => item.bytes > 0));
  const system = $derived(Math.max(0, (catalog?.capacity ?? 0) - (catalog?.free ?? 0) - collections - (hosting?.bytes ?? 0) - (catalog?.partial ?? 0)));

  async function run(action?: LibraryAction) {
    if (loading) return;
    clearTimeout(timer);
    if (!action && document.hidden) {
      timer = setTimeout(() => void run(), 3000);
      return;
    }
    // A click can supersede a slow read. Never replay a write or render a stale poll.
    const request = ++requestId;
    const focus = document.activeElement?.closest<HTMLElement>('[data-row]');
    if (action) {
      if (action.action === 'download') requested = available.find(i => i.publisher === action.publisher && i.release.id === action.id)?.release;
      loading = true;
      error = '';
      completed = '';
      refreshing = action.action === 'refresh' ? action.url : '';
    }
    try {
      const next = await libraryState(action);
      if (closed || request !== requestId) return;
      error = '';
      const finished = transfer ?? requested;
      if (finished && !next.transfer && !next.error && next.installed.some(({ release }) =>
        release.id === finished.id && release.generation === finished.generation)) {
        completed = finished.id;
      }
      if (!next.busy) { refreshing = ''; requested = undefined; }
      catalog = next;
      timer = setTimeout(() => void run(), catalog.busy ? 700 : 30000);
      if (catalog.busy) return;
      if (catalog.error === 'Space') error = 'Not enough space for a separate verified copy. Installed collections have not changed.';
      else if (catalog.error === 'Signature') error = 'The index signature is invalid or the publisher key changed.';
      else if (catalog.error === 'Io') error = embedded
        ? 'The browser could not read the source. Check network access and CORS permissions, or reopen the files for a local registry.'
        : 'Could not reach the source. Check the URL and network connection.';
      else if (catalog.error) error = catalog.error;
      else if (editor === 'add' && catalog.sources.some(s => s.url === url.trim().replace(/\/index\.json$|\/$/, ''))) {
        url = ''; editor = '';
      }
    } catch (cause) {
      if (closed || request !== requestId) return;
      refreshing = '';
      requested = undefined;
      const reason = cause instanceof Error ? cause.message : 'Library unavailable.';
      error = action?.action === 'remove' ? `Couldn’t remove ${collectionName(action.id)}. ${reason}`
        : action?.action === 'forget' ? `Couldn’t remove ${action.url}. ${reason}` : reason;
    }
    finally {
      if (request === requestId) loading = false;
      if (focus && !closed) {
        await tick();
        if (!closed && document.activeElement === document.body) {
          const row = focus.isConnected ? focus : list.querySelector<HTMLElement>(`[data-row="${CSS.escape(focus.dataset.row ?? '')}"]`);
          row?.querySelector<HTMLElement>('button:enabled')?.focus({ preventScroll:true });
        }
      }
    }
  }
  let modelRequest = 0;
  async function model(enabled?: boolean) {
    const request = ++modelRequest;
    saving = enabled !== undefined;
    modelError = '';
    try {
      const res = await fetch(`${modelPath}/manifest.json`, {
        mode:'same-origin', redirect:'error', cache:'no-store',
        ...(enabled === undefined ? {} : { method:'POST', headers:{ 'X-Omnipotent-Hosting':enabled?'on':'off' } }),
      });
      if (!res.ok) throw new Error();
      const next = await res.json();
      if (!closed && request === modelRequest) hosting = next;
    } catch { if (request === modelRequest) modelError = 'Could not access model hosting. Check the local host and retry.'; }
    finally { if (request === modelRequest) saving = false; }
  }
  function save(values: Partial<typeof preferences>) {
    if (!change(values)) error = 'Browser storage unavailable. Preferences will reset on reload.';
  }
  function track() {
    const current = links.filter(([id]) => (document.getElementById(id)?.getBoundingClientRect().top ?? Infinity) <= 100);
    active = current.at(-1)?.[0] ?? 'storage';
  }
  function jump() {
    const element = document.getElementById(location.hash.slice(1));
    if (element) element.scrollIntoView();
    track();
  }
  $effect(() => {
    const id = active;
    void tick().then(() => {
      // A power change can mount Settings in an offscreen iframe. Move only
      // the horizontal tab strip, never the page containing the device.
      if (closed) return;
      const link = document.querySelector(`nav[aria-label="Settings sections"] [href="#${id}"]`);
      const nav = link?.parentElement;
      if (!link || !nav || nav.scrollWidth <= nav.clientWidth) return;
      const tab = link.getBoundingClientRect(), strip = nav.getBoundingClientRect();
      nav.scrollLeft += Math.min(0, tab.left - strip.left) + Math.max(0, tab.right - strip.right);
    });
  });
  let initialJump = true;
  $effect(() => {
    if (initialJump && catalog && links.some(([id]) => location.hash === `#${id}`)) {
      initialJump = false;
      void tick().then(() => { if (!closed) jump(); });
    }
  });
  onMount(() => {
    if (location.pathname !== '/settings') history.replaceState({}, '', `/settings#${location.pathname.slice(1)}`);
    void import('./Models.svelte').then(module => Models = module.default).catch(() => modelError = 'Model settings are unavailable. Reload to retry.');
    if (!hosting && !embedded) void model();
    // A seeded page can paint and accept input before any revalidation.
    if (!catalog) void run();
    else timer = setTimeout(() => void run(), catalog.busy || catalog.error ? 700 : 3000);
    const refreshHosting = hosting?.configurable ? setTimeout(() => { if (!saving) void model(); }, 3000) : undefined;
    window.addEventListener('scroll',track);
    window.addEventListener('hashchange',jump);
    return () => {
      closed = true; clearTimeout(timer); clearTimeout(refreshHosting);
      window.removeEventListener('scroll',track);
      window.removeEventListener('hashchange',jump);
    };
  });
</script>

{#snippet disclosure(id: string, label: string, value: string, content: import('svelte').Snippet)}
  {const open = $derived(expanded.includes(id))}
  <button class="disclosure" aria-expanded={open} aria-controls={id}
    onclick={() => expanded = open ? expanded.filter(key => key !== id) : [...expanded, id]}>
    <span>{label}</span><small>{value}</small>{@render icon('M9 5l7 7-7 7')}
  </button>
  <div class="fold" {id} inert={!open}><div><div class="panel">{@render content()}</div></div></div>
{/snippet}

{#snippet icon(path: string)}
  <svg viewBox="0 0 24 24" aria-hidden="true"><path d={path}/></svg>
{/snippet}
{#snippet options(name: string, key: string)}
  <button class="plain" aria-expanded={editor === key} aria-label={`Options for ${name}`} onclick={() => editor = editor === key ? '' : key}>•••</button>
{/snippet}

<div class="directory">
  <aside>
    <h1>Settings</h1>
    <nav aria-label="Settings sections">
      {#each links as [id, label, path]}
        <a href={`#${id}`} onclick={event => { if (embedded) { event.preventDefault(); history.replaceState({}, '', `#${id}`); jump(); } }} aria-current={active === id ? 'location' : undefined}>{@render icon(path)}{label}</a>
      {/each}
    </nav>
  </aside>
  <div class="list" bind:this={list}>
    {#if error}<div class="notice" role="alert">{error} <Button onclick={() => run()}>Reload</Button></div>
    {:else if !catalog}
      <div class="skeleton" role="status">Opening library…<i></i><i></i><i></i></div>
    {:else if !transfer && catalog.busy && !refreshing}<div class="notice" role="status">{catalog.busy}…</div>{/if}
    {#if catalog}
      <section id="storage">
        <h2>Storage</h2>
        <div class="meter">
          <div class="heading"><strong>{size(used)} used</strong><small>{size(catalog.free, 2)} free</small></div>
          {#if total}<div class="bar" aria-hidden="true">{#each storage as item (item.label)}<i style:background={item.color} style:flex={item.bytes}></i>{/each}<i style:flex={catalog.free}></i></div>{/if}
          <div class="legend">{#each storage as item}<span><i style:background={item.color}></i>{item.label} <b>{size(item.bytes)}</b></span>{/each}</div>
        </div>
        {#snippet breakdown()}
          {#each files as file (file.id)}
            {const bundle = $derived(inspected.find(b => b.id === file.id))}
            {#if bundle}
              {const s = $derived(bundle.sections)}
              {#snippet technical()}
              <dl>
                <dt>Compressed articles</dt><dd>{size(s.records)}</dd>
                <dt>Routing and centroids</dt><dd>{size(s.routing)}</dd>
                <dt>Codebooks</dt><dd>{size(s.codebooks)}</dd>
                <dt>Vector codes</dt><dd>{size(s.codes)}</dd>
                <dt>Reranking vectors</dt><dd>{size(s.vectors)}</dd>
                <dt>Vector norms</dt><dd>{size(s.norms)}</dd>
                <dt>Passage mappings</dt><dd>{size(s.mappings)}</dd>
                <dt>Header and article directory</dt><dd>{size(s.directory)}</dd>
                <dt>Compression dictionary</dt><dd>{size(s.dictionary)}</dd>
              </dl>
              {/snippet}
              {#snippet parts()}
                <small>Generation {bundle.generation} · {bundle.articles.toLocaleString()} articles · {bundle.rows.toLocaleString()} vectors</small>
                <dl>
                  <dt>Article content</dt><dd>{size(s.records)}</dd>
                  <dt>Search index</dt><dd>{size(indexBytes(bundle))}</dd>
                  <dt>Metadata</dt><dd>{size(s.directory + s.mappings + s.dictionary)}</dd>
                </dl>
                {@render disclosure(`technical-${file.id}`, 'Technical details', '', technical)}
              {/snippet}
              {@render disclosure(`file-${file.id}`, file.title, size(file.bytes), parts)}
            {:else}
              <div class="plain-file">{file.title}<small>{size(file.bytes)}</small></div>
            {/if}
          {/each}
          <dl>
            {#if overhead}<dt>Collection metadata</dt><dd>{size(overhead)}</dd>{/if}
            {#if hosting?.bytes}<dt>Search model</dt><dd>{size(hosting.bytes)}</dd>{/if}
            {#if catalog?.flash}<dt>Firmware</dt><dd>{size(catalog.flash.firmware)}</dd><dt>Reserved</dt><dd>{size(catalog.flash.reserved)}</dd>{/if}
            {#if system}<dt>{catalog?.flash ? 'System & allocations' : 'Other disk usage'}</dt><dd>{size(system)}</dd>{/if}
            <dt>Total capacity</dt><dd>{size(total)}</dd>
          </dl>
        {/snippet}
        {@render disclosure('storage-breakdown', 'Storage breakdown', `${files.length} ${files.length === 1 ? 'collection' : 'collections'}`, breakdown)}
        {#if usage}
          {const memory = $derived(usage)}
          {#snippet buffers()}
            <small>RAM reserved for search, separate from disk space.</small>
            <dl>
              <dt>Vector workspace</dt><dd>{size(memory.workspace_bytes)}</dd>
              <dt>Routing cache</dt><dd>{size(memory.cache_bytes)}</dd>
              <dt>Article decoder</dt><dd>{size(memory.decoder_bytes)}</dd>
            </dl>
          {/snippet}
          {@render disclosure('search-memory', 'Search memory', size(memory.workspace_bytes + memory.cache_bytes + memory.decoder_bytes), buffers)}
        {:else if usageFailed}
          <small>Index details unavailable. Collection totals include indexes.</small>
        {:else}
          <small>Reading index details…</small>
        {/if}
        {#if catalog.partial || catalog.available.some(item => item.staged != null || item.blocked)}
          <div class="row"><div>Temporary files<small>{catalog.partial ? `${size(catalog.partial)} of incomplete downloads` : 'Space reserved for a download'}</small></div>
            {#if !transfer}<Button disabled={busy} onclick={() => { if (confirm('Clear incomplete downloads? They will restart from the beginning.')) void run({action:'clear_partial'}); }}>Clear</Button>{/if}
          </div>
        {/if}
      </section>
      {#snippet progress(active: NonNullable<Bootstrap['catalog']['transfer']>)}
          {const percent = $derived(active.total ? Math.min(100, active.bytes * 100 / active.total) : 0)}
          <div class="transfer">
            <div class="heading"><small role="status">{phaseNames[active.phase]} · Generation {active.generation}</small><strong>{Math.floor(percent)}%</strong></div>
            <div class="track" role="progressbar" aria-label={`Downloaded bytes for ${collectionName(active.id, active.generation)}`} aria-valuenow={active.bytes} aria-valuemax={active.total}><i style:transform={`scaleX(${percent / 100})`}></i></div>
            <div class="controls"><small>{size(active.bytes)} of {size(active.total)}</small>
              {#if active.phase === 'downloading' || active.phase === 'verifying'}
                <Button disabled={loading} onclick={() => run({action:'pause', job:active.job})}>Pause</Button>
                <Button disabled={loading} onclick={() => { if (confirm('Discard this incomplete download? The installed copy will stay available.')) void run({action:'cancel',job:active.job}); }}>Cancel</Button>
              {/if}
            </div>
            {#if installed.some(item => item.release.id === active.id && item.auto)}<small>Pausing or cancelling also turns off automatic updates for this collection.</small>{/if}
          </div>
      {/snippet}
      <section id="collections">
        <div class="heading"><h2>Collections</h2><button class="action" aria-controls="offers" aria-expanded={browsing} onclick={() => browsing = !browsing}>{browsing ? 'Close' : '+ Browse'}</button></div>
        <h3>Installed <span>{installed.length + Number(!!local)}</span></h3>
        {#if unlisted && transfer}<div class="entry">{displayName(transfer.id)}{@render progress(transfer)}</div>{/if}
        {#if catalog.visible && preview.title && preview.articles !== undefined && preview.bytes !== undefined}
          <div class="row" data-row="local">{@render icon('M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M2 12h20M12 2q-9 10 0 20 9-10 0-20')}<div>{preview.title}<small>{preview.articles.toLocaleString()} articles</small></div><small>{size(preview.bytes)}</small>{@render options(preview.title,'local')}</div>
          <div class="fold" inert={editor !== 'local'}><div><div class="editor">The original file will stay on disk.<Button disabled={busy} onclick={() => { editor = ''; void run({action:'set_local',visible:false}); }}>Remove from library</Button></div></div></div>
        {:else if !installed.length}<p>No installed collections.</p>{/if}
        {#each installed as { publisher, release, auto } (`${publisher}:${release.id}`)}
          {const update = $derived(available.find(i => i.publisher === publisher && i.release.id === release.id))}
          <div class="entry" data-row={`${publisher}:${release.id}`}>
          <div class="row">{@render icon(symbol(release))}<div>{title(release)}<small>{details(release)}</small>
            {#if completed === release.id}<small class="ready" role="status">✓ Ready to use</small>{/if}
          </div><small>{size(release.bytes)}</small>{@render options(title(release),`book:${release.id}`)}</div>
          {#if transfer?.id === release.id}{@render progress(transfer)}
          {:else if update}{@render offer(update, true)}{/if}
          <div class="fold" inert={editor !== `book:${release.id}`}><div>
            <div class="editor browse">
              <div class="row"><div>Automatic updates<small>Check every 15 minutes. Keep the installed copy until its replacement is verified.</small></div>
                <Switch label={`Automatic updates for ${title(release)}`} checked={auto} disabled={busy || (!auto && preferences.offline)} onCheckedChange={enabled => void run({action:'auto_update',id:release.id,publisher,enabled})} />
              </div>
              <div class="row"><div>{auto ? 'Turn off automatic updates before removing.' : 'Delete the downloaded copy?'}</div><Button disabled={busy || auto} onclick={() => { editor = ''; void run({ action:'remove', id:release.id, publisher }); }}>Remove download</Button></div>
            </div>
          </div></div>
          </div>
        {/each}
        {#snippet offer(item: Offer, updating = false)}
          {const { publisher, release, compatible, staged, required, blocked } = $derived(item)}
          <div class="row">{#if !updating}{@render icon(symbol(release))}{/if}<div>{updating ? 'Update available' : title(release)}<small>{details(release)} · {size(release.bytes)}</small>
            {#if !compatible}<small>Incompatible format or model ({release.format})</small>
            {:else if blocked}<small>Resume or clear the other incomplete download first.</small>
            {:else if required > extent}<small>Needs {size(required)} of contiguous space. {size(extent)} available. {updating ? 'The installed copy stays in place.' : ''}</small>
            {:else if staged != null}<small>Paused · {size(staged)} downloaded</small>{/if}</div>
            {#if compatible}<Button disabled={busy || preferences.offline || blocked || required > extent} onclick={() => run({action:'download', id:release.id, publisher})}>{staged != null ? 'Resume' : updating ? 'Update' : 'Download'}</Button>{/if}
          </div>
        {/snippet}
        {#if downloads.length}
          <h3>Downloads <span>{downloads.length}</span></h3>
          {#each downloads as item (`${item.publisher}:${item.release.id}`)}
            <div class="entry" data-row={`${item.publisher}:${item.release.id}`}>
              {#if transfer?.id === item.release.id}
                <div class="row">{@render icon(symbol(item.release))}<div>{title(item.release)}</div><small>{size(item.release.bytes)}</small></div>
                {@render progress(transfer)}
              {:else}{@render offer(item)}{/if}
            </div>
          {/each}
        {/if}
        <div id="offers" class="fold" inert={!browsing}><div>
          {const restore = $derived(!catalog.visible && !preview.registry_only && preview.title)}
          <h3>Available <span>{choices.length + Number(!!restore)}</span></h3>
          {#if restore}<div class="row"><div>{preview.title}<small>Local file</small></div><Button disabled={busy} onclick={() => run({ action:'set_local', visible:true })}>Restore</Button></div>{/if}
          {#each choices as item (`${item.publisher}:${item.release.id}`)}
            <div class="entry" data-row={`${item.publisher}:${item.release.id}`}>{@render offer(item)}</div>
          {/each}
          {#if !catalog.sources.length}<p><a href="#sources" onclick={() => editor = 'add'}>Add a source</a> to find more collections.</p>
          {:else if !choices.length && !restore}<p>No other collections available.</p>{/if}
        </div></div>
      </section>
      <section id="sources">
        <div class="heading"><h2>Sources</h2><button class="action" aria-controls="add-source" aria-expanded={editor === 'add'} onclick={() => editor = editor === 'add' ? '' : 'add'}>{editor === 'add' ? 'Cancel' : '+ Add source'}</button></div>
        <div class="fold" id="add-source" inert={editor !== 'add'}><div>
          <form class="editor" onsubmit={e => { e.preventDefault(); if (!busy && !preferences.offline) void run({action:'add',url:url.trim()}); }}>
            <label for="source">Index URL</label>
            <Input id="source" type="url" required bind:value={url} placeholder="https://example.org/index.json" maxlength={1500} />
            <Button type="submit" class="primary" disabled={busy || preferences.offline}>Add</Button>
          </form>
        </div></div>
        {#if preferences.offline}<p>Turn off Offline only to connect to sources.</p>{/if}
        {#each catalog.sources as source (source.url)}
          <div class="row" data-row={source.url}>{@render icon(sections[2][2])}<div>{#if source.url === central}<strong>Central</strong><small>{source.url}/index.json</small>{:else}{source.url}/index.json{/if}<small role="status">{refreshing === source.url ? 'Refreshing…' : 'Signature verified'}</small></div>
            <button class={['plain', { refreshing: refreshing === source.url }]} aria-label={`Refresh ${source.url}`} disabled={busy || preferences.offline} onclick={() => run({ action:'refresh',url:source.url })}>{@render icon('M20 10a8 8 0 1 0-1.3 7M20 4v6h-6')}</button>
            {@render options(source.url,source.url)}
          </div>
          <div class="fold" inert={editor !== source.url}><div><div class="editor">Installed collections will stay on this device.<Button disabled={busy} onclick={() => { editor = ''; void run({action:'forget',url:source.url}); }}>Remove source</Button></div></div></div>
        {:else}<p>No sources yet. Add a signed index to browse downloads.</p>{/each}
      </section>
    {/if}
    <section id="model">
      <h2>Models</h2>
      {#if Models}<Models {snapshot} resetSearch={() => stopLoading(true)} {searchBackend} {size} title={collectionName} />{/if}
      {#if hosting?.configurable}
        <div class="row"><div>Host search model on Omnipotent<small>{hosting.hosted ? 'Browsers can load the model from this device.' : 'Browsers without a cached copy download from Hugging Face.'}</small></div>
          <Switch label="Host search model on Omnipotent" disabled={saving || preferences.offline} checked={hosting.hosted} onCheckedChange={value => void model(value)} />
        </div>
      {/if}
      {#if modelError}<p role="alert">{modelError}</p>{/if}
    </section>
    {#if battery}
      <section id="power"><h2>Power</h2><div class="row">
        {#if battery.state === 'not_present'}<div>Battery<small>No battery connected</small></div>
        {:else}
          <div>Battery<small>{battery.state.charAt(0).toUpperCase() + battery.state.slice(1)}{#if battery.state === 'discharging' && battery.seconds} · About {Math.round(battery.seconds / 60)} minutes remaining{/if}</small></div>
          {battery.state === 'full' ? 100 : battery.percent}%
        {/if}
      </div></section>
    {/if}
    {#if wifi}
      <section id="network"><h2>Network</h2><div class="row"><div>Wi-Fi<small>{wifi.state === 'connected' ? 'Connected' : 'Disconnected'}</small></div>{#if wifi.state === 'connected' && wifi.dbm != null}{wifi.dbm} dBm{/if}</div></section>
    {/if}
    <section id="preferences">
      <h2>Preferences</h2>
      <div class="row"><div>Offline only<small>Prevent external downloads, source checks and online images in this browser.</small></div><Switch label="Offline only" checked={preferences.offline} disabled={saving} onCheckedChange={offline => { if (offline) stopLoading(); save({offline}); }} /></div>
      <div class="row"><div>Online images<small>Load images from Wikimedia as you read.</small></div><Switch label="Online images" disabled={preferences.offline} checked={preferences.images && !preferences.offline} onCheckedChange={images => save({images})} /></div>
      {#if 'caches' in window}
        <div class="row"><div>Saved articles<small>Keep up to 20 recently opened articles in this browser for offline reading. Images aren’t saved.</small></div>
          <Button disabled={articlesCleared} onclick={async () => {
            try { await clearArticles(); articlesCleared = true; }
            catch { error = 'Could not clear saved articles.'; }
          }}>{articlesCleared ? 'Cleared' : 'Clear articles'}</Button>
        </div>
      {/if}
      <div class="row"><div>Remember searches<small>Suggest the last eight searches in this browser. Turning this off clears them.</small></div><Switch label="Remember searches" disabled={false} checked={preferences.history} onCheckedChange={history => save({history})} /></div>
    </section>
  </div>
</div>

<style>
  .directory { display:grid; grid-template-columns:14rem minmax(0,1fr); gap:5rem; align-items:start; margin-top:3.25rem; }
  aside { position:sticky; top:2rem; }
  h1,h2 { margin:0; font-weight:600; }
  h1 { font-size:2rem; letter-spacing:-.055em; line-height:1.18; }
  h2 { font-size:1.27rem; letter-spacing:-.035em; line-height:1.25; display:flex; align-items:center; min-height:2.65rem; }
  nav { margin-top:1.8rem; display:grid; gap:.15rem; }
  nav a { display:flex; gap:.75rem; align-items:center; min-height:44px; padding:.7rem .85rem; color:var(--muted); border-radius:.55rem; text-decoration:none; font-size:.95rem; }
  nav a:hover,.plain:hover { background:var(--hover); color:var(--ink); }
  nav a[aria-current],.action:hover { color:var(--accent); background:var(--selected); font-weight:600; }
  svg { width:1.22rem; height:1.22rem; fill:none; stroke:currentColor; stroke-width:1.65; stroke-linecap:round; stroke-linejoin:round; flex:none; }
  section { scroll-margin-top:2rem; }
  section+section { margin-top:2.55rem; }
  section:last-child { min-height:calc(100svh - 6rem); }
  .heading,.row,.editor,.legend,.legend span { display:flex; align-items:center; justify-content:space-between; gap:.8rem; }
  .row { min-height:4.15rem; padding:.89rem 0; border-bottom:1px solid var(--line); font-size:.975rem; }
  .row > div { flex:1; min-width:0; overflow-wrap:anywhere; }
  .row:last-child { border:0; }
  h3 { display:flex; align-items:center; gap:.55rem; color:var(--muted); margin:1.15rem 0 .25rem; font-size:.78rem; text-transform:uppercase; letter-spacing:.075em; font-weight:600; }
  h3 span { font-variant-numeric:tabular-nums; letter-spacing:normal; }
  .entry { border-bottom:1px solid var(--line); }
  .entry > .row { border:0; }
  .entry .editor { margin-bottom:.9rem; }
  .entry > .row + .row { padding-top:0; }
  .transfer { padding:0 0 .9rem; font-variant-numeric:tabular-nums; overflow-wrap:anywhere; }
  .ready { color:var(--accent); font-weight:600; }
  .track { height:.42rem; background:var(--line); border-radius:1rem; overflow:hidden; margin:.5rem 0 .7rem; }
  .track i { display:block; height:100%; background:var(--accent); transform-origin:left; }
  .skeleton { min-height:28rem; color:var(--muted); }
  .skeleton i { display:block; height:3rem; margin:1rem 0; background:var(--line); border-radius:.5rem; opacity:.5; }
  .skeleton i:first-child { height:7rem; }
  .controls { display:flex; flex-wrap:wrap; gap:.5rem; align-items:center; }
  .controls small { margin-right:auto; }
  .row > svg { color:var(--muted); }
  p,small,.editor,.notice { color:var(--muted); font-size:.875rem; line-height:1.45; }
  small { display:block; margin-top:.18rem; }
  .meter { padding:1.25rem 0 1.4rem; border-bottom:1px solid var(--line); font-variant-numeric:tabular-nums; }
  .bar { display:flex; height:.7rem; border-radius:1rem; overflow:hidden; background:var(--line); margin:.7rem 0 1rem; }
  .bar i:not(:last-child) { min-width:1px; }
  .legend { flex-wrap:wrap; justify-content:start; gap:.5rem 1.15rem; font-size:.825rem; color:var(--muted); }
  .disclosure,.plain-file { display:flex; align-items:center; gap:.65rem; width:100%; min-height:3.4rem; text-align:left; padding:.5rem 0; font-size:.95rem; overflow-wrap:anywhere; }
  .disclosure small,.plain-file small { margin:0 0 0 auto; white-space:nowrap; font-weight:400; }
  .disclosure svg { width:1rem; color:var(--muted); }
  .disclosure:hover,.disclosure[aria-expanded=true] { color:var(--accent); }
  .disclosure[aria-expanded=true] svg { transform:rotate(90deg); color:inherit; }
  .disclosure:focus-visible { outline:2px solid var(--accent); outline-offset:2px; }
  .fold { display:grid; grid-template-rows:1fr; }
  .fold[inert] { grid-template-rows:0fr; visibility:hidden; }
  .fold > div { min-height:0; overflow:hidden; }
  .panel { border-left:1px solid var(--line); padding:.25rem 0 .25rem 1rem; }
  .panel .disclosure,.plain-file { min-height:2.9rem; font-size:.9rem; }
  .panel dl { display:grid; grid-template-columns:1fr auto; gap:.4rem 1rem; margin:.5rem 0; font-size:.875rem; color:var(--muted); }
  .panel dd { margin:0; text-align:right; color:var(--ink); font-variant-numeric:tabular-nums; }
  .legend span { gap:.35rem; }
  .legend i { width:.54rem; height:.54rem; border-radius:50%; }
  b { font-weight:400; color:var(--ink); }
  button { border:0; background:none; font:600 .9rem Allo,sans-serif; min-height:44px; min-width:44px; color:inherit; border-radius:.55rem; cursor:pointer; }
  .plain { display:grid; place-items:center; margin-inline:-.4rem; letter-spacing:.1rem; }
  .action { color:var(--accent); margin-right:-.5rem; padding:0 .5rem; }
  button:disabled { opacity:.5; cursor:default; }
  .editor { flex-wrap:wrap; padding:1rem; background:var(--hover); border-radius:.55rem; }
  .browse { display:block; }
  form label { width:100%; }
  form :global(input) { flex:1 1 13rem; }
  .notice { position:sticky; top:.5rem; background:var(--paper); padding:.6rem 0; z-index:1; }
  [role=alert] { color:var(--accent); }
  .plain[aria-expanded=true] { color:var(--accent); background:var(--selected); }
  @media(prefers-reduced-motion:no-preference) {
    nav a, button { transition:color .16s,background-color .16s; }
    .disclosure svg { transition:transform .18s cubic-bezier(.22,1,.36,1); }
    .fold { transition:grid-template-rows .18s ease,visibility .18s; }
    .refreshing svg { animation:spin .85s linear infinite; }
    .track i { transition:transform .22s ease-out; }
  }
  @keyframes spin { to { transform:rotate(1turn); } }
  @media(max-width:64rem) { .directory { grid-template-columns:12rem minmax(0,1fr); gap:3rem; } }
  @media(max-width:50rem) {
    .directory { display:block; margin-top:1.6rem; }
    aside { position:sticky; top:-2.9rem; background:var(--paper); z-index:2; }
    h1 { font-size:1.8rem; }
    nav { display:flex; overflow:auto; scrollbar-width:none; margin:.65rem -1rem 1rem; padding:.35rem 1rem; background:var(--paper); }
    nav a { flex:none; gap:.5rem; font-size:.9rem; }
    section { scroll-margin-top:4rem; }
    .row { gap:.65rem; }
    .row > svg { display:none; }
    .notice { top:3.6rem; }
    .legend { display:grid; grid-template-columns:1fr 1fr; gap:.5rem; }
    .legend span { display:grid; grid-template-columns:auto 1fr; gap:0 .45rem; }
    .legend b { grid-column:2; }
  }
</style>
