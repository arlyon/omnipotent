<script lang="ts">
  import SettingsPage from './ui/SettingsPage.svelte';
  import { navigation, embedded, observeRoute } from '../../shared/device.ts';
  const {location, history} = navigation();
  import { onMount, tick } from 'svelte';
  import { libraryState, type Bootstrap, type LibraryAction, type readPreview, type readStatus } from './api.ts';
  import { preferences, change } from './preferences.svelte.ts';
  import { clearArticles } from './offline.svelte.ts';
  let articlesCleared = $state(false);
  import Button from './ui/Button.svelte';
  import Input from './ui/Input.svelte';
  import Switch from './ui/Switch.svelte';

  let { preview, status, stopLoading, searchBackend, catalog = $bindable() }: {
    catalog: Bootstrap['catalog'] | undefined;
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
    ['device','Device information','M12 22a10 10 0 1 0 0-20 10 10 0 1 0 0 20M12 11v6M12 7v.5'],
    ['preferences','Preferences','M3 7h4m4 0h10M3 17h10m4 0h4M7 7a2 2 0 1 0 4 0 2 2 0 1 0-4 0m6 10a2 2 0 1 0 4 0 2 2 0 1 0-4 0'],
  ];
  const battery = $derived(status?.battery.state === 'unsupported' ? undefined : status?.battery);
  const wifi = $derived(status?.wifi.state === 'unsupported' ? undefined : status?.wifi);
  const links = $derived([sections[1],sections[3],sections[2],sections[0],...sections.slice(4)].filter(([id]) => id === 'power' ? battery : id === 'network' ? wifi : true));
  let active = $state('collections');
  let loading = $state(false);
  let requestId = 0;
  let refreshing = $state('');
  let browsing = $state(true);
  let installedQuery = $state('');
  let sourceFilter = $state('');
  let kind = $state('');
  let directory = $state<{resetSearch:()=>void}>();
  let Catalogue = $state<typeof import('./Catalogue.svelte').default>();
  $effect(()=>{
    if(active==='collections' && !Catalogue) void import('./Catalogue.svelte').then(m=>Catalogue=m.default).catch(()=>error='Could not open the catalogue. Reload to retry.');
    if(active==='model' && !Models) void import('./Models.svelte').then(m=>Models=m.default).catch(()=>modelError='Model settings are unavailable. Reload to retry.');
  });
  type Plan = Awaited<ReturnType<typeof import('./api.ts').planInstall>>;
  let queue = $state<Plan['leaves']>([]);
  let pending = $state<Plan['leaves'][number]>();
  async function browse(source = '', type = '') {
    directory?.resetSearch();
    sourceFilter = source;
    kind = type;
    browsing = true;
    navigate('collections');
    await tick();
    list.querySelector<HTMLInputElement>('#offers input[type=search]')?.focus({preventScroll:!source});
  }
  function advance() {
    if (!catalog || busy || preferences.offline || error || catalog.error || catalog.transfer) return;
    if (pending && !catalog.installed.some(i=>i.publisher===pending?.publisher && i.release.sha256===pending.sha256)) return;
    pending=undefined;
    while (queue.length) {
      const leaf=queue[0];
      if (catalog.installed.some(i=>i.publisher===leaf.publisher && i.release.id===leaf.id && i.release.generation>=leaf.generation)) {queue=queue.slice(1);continue;}
      const current=available.find(i=>i.publisher===leaf.publisher && i.release.id===leaf.id);
      if (!current || current.release.sha256!==leaf.sha256 || current.release.generation!==leaf.generation) {
        error='The catalogue changed. Review the selection again.';queue=[];return;
      }
      pending=leaf;queue=queue.slice(1);
      void run({action:'download',publisher:leaf.publisher,id:leaf.id});return;
    }
  }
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
  const loadStorage = () => import('./Storage.svelte');
  const loadSources = () => import('./Sources.svelte');
  const phaseNames = { downloading:'Downloading', verifying:'Verifying', activating:'Activating', pausing:'Pausing', cancelling:'Cancelling' };
  const extent = $derived(catalog?.largest ?? catalog?.free ?? 0);
  const available = $derived.by(() => {
    const best=new Map<string,Offer>();
    for (const item of catalog?.available ?? []) {
      const key=`${item.publisher}:${item.release.id}`;
      if ((best.get(key)?.release.generation??0)<item.release.generation) best.set(key,item);
    }
    return [...best.values()].filter(item=>!catalog?.installed.some(other => other.publisher===item.publisher && other.release.id===item.release.id && other.release.generation>=item.release.generation));
  });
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
  function displayName(id: string) {
    return id.replaceAll('-', ' ').replace(/\b\w/g, c => c.toUpperCase());
  }
  function size(n: number, precision = 1) {
    if (n < 1024) return `${n} B`;
    if (n < 1024 ** 2) return `${+(n / 1024).toFixed(1)} KiB`;
    const unit = n >= 1024 ** 4 ? 4 : n >= 1024 ** 3 ? 3 : 2;
    return `${+(n / 1024 ** unit).toFixed(precision)} ${['MiB','GiB','TiB'][unit - 2]}`;
  }
  const snapshot = $derived(catalog && JSON.stringify([catalog.visible, catalog.installed.map(i => i.release.sha256)]));
  const total = $derived(catalog?.flash?.total ?? catalog?.capacity ?? 0);
  const used = $derived(Math.max(0, total - (catalog?.free ?? 0)));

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
      if (action.action === 'cancel') {queue=[];pending=undefined;}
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
      if (request === requestId) {
        loading = false;
        if (!closed && (queue.length || pending)) advance();
      }
      if (focus && !closed) {
        await tick();
        if (!closed && document.activeElement === document.body) {
          const row = focus.isConnected ? focus : list.querySelector<HTMLElement>(`[data-row="${CSS.escape(focus.dataset.row ?? '')}"]`);
          row?.querySelector<HTMLElement>('button:enabled')?.focus({ preventScroll:true });
        }
      }
    }
  }
  function manage(key:string) {
    installedQuery=''; browsing=false; navigate('collections'); editor=key;
  }
  function save(values: Partial<typeof preferences>) {
    if (!change(values)) error = 'Browser storage unavailable. Preferences will reset on reload.';
  }
  function jump() {
    const id = location.hash.slice(1);
    active = links.some(([key]) => key === id) ? id : 'collections';
    editor = '';
  }
  function navigate(id: string) {
    history.pushState({}, '', `/settings#${id}`);
    jump();
  }
  onMount(() => {
    if (location.pathname !== '/settings') history.replaceState({}, '', `/settings#${location.pathname.slice(1)}`);
    // A seeded page can paint and accept input before any revalidation.
    if (!catalog || catalog.pages>1) void run();
    else timer = setTimeout(() => void run(), catalog.busy || catalog.error ? 700 : 3000);
    jump();
    const stop = observeRoute(jump);
    window.addEventListener('popstate',jump);
    window.addEventListener('hashchange',jump);
    return () => {
      closed = true; clearTimeout(timer);
      stop();
      window.removeEventListener('popstate',jump);
      window.removeEventListener('hashchange',jump);
    };
  });
</script>


{#snippet icon(path: string)}
  <svg viewBox="0 0 24 24" aria-hidden="true"><path d={path}/></svg>
{/snippet}
{#snippet options(name: string, key: string)}
  <button class="plain" aria-haspopup="dialog" aria-label={`Options for ${name}`} onclick={() => editor = key}>•••</button>
{/snippet}

<div class="directory">
  <aside>
    <h1>Settings</h1>
    <nav aria-label="Settings sections">
      {#each links as [id, label, path]}
        <a href={`#${id}`} title={label} aria-label={label} onclick={event => { event.preventDefault(); navigate(id); }} aria-current={active === id ? 'page' : undefined}>{@render icon(path)}<span>{label}</span></a>
      {/each}
    </nav>
    {#if catalog && total}<div class="capacity"><small>Device storage</small><progress value={used} max={total}></progress><small>{size(catalog.free)} free of {size(total)}</small></div>{/if}
  </aside>
  <div class="list" bind:this={list}>
    {#if error}<div class="notice" role="alert">{error} <Button onclick={() => run()}>Reload</Button></div>
    {:else if !catalog}
      <div class="skeleton" role="status">Opening library…<i></i><i></i><i></i></div>
    {:else if !transfer && catalog.busy && !refreshing}<div class="notice" role="status">{catalog.busy}…</div>{/if}
    {#if catalog}
      <section hidden={active!=='storage'} id="storage">
        <h2>Storage</h2>
        {#if active==='storage'}
          {#await loadStorage()}<p>Reading storage…</p>
          {:then module}<module.default {catalog} {preview} {size} {title} {snapshot} {total} {used} {manage} browse={()=>browse()}/>
          {:catch}<p role="alert">Storage details unavailable. Reconnect and retry.</p>{/await}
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
      <section id="collections" hidden={active!=='collections'}>
        <div class="heading"><h2>Collections</h2><div class="tabs"><button aria-pressed={browsing} onclick={()=>browsing=true}>Browse</button><button aria-pressed={!browsing} onclick={()=>browsing=false}>Installed · {installed.length + Number(!!local)}</button></div></div>
        <div hidden={browsing} class="installed">
        <Input type="search" aria-label="Search installed collections" placeholder="Search installed collections" bind:value={installedQuery}/>
        {#if unlisted && transfer}<div class="entry">{displayName(transfer.id)}{@render progress(transfer)}</div>{/if}
        {#if catalog.visible && preview.title && preview.articles !== undefined && preview.bytes !== undefined}
          <div class="row" data-row="local">{@render icon('M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M2 12h20M12 2q-9 10 0 20 9-10 0-20')}<div>{preview.title}<small>{preview.articles.toLocaleString()} articles</small></div><small>{size(preview.bytes)}</small>{@render options(preview.title,'local')}</div>
          {#if editor==='local'}<SettingsPage title={preview.title} close={()=>editor=''}>The original file will stay on disk.<Button disabled={busy} onclick={() => { editor = ''; void run({action:'set_local',visible:false}); }}>Remove from library</Button></SettingsPage>{/if}
        {:else if !installed.length}<p>No installed collections.</p>{/if}
        {#each installed.filter(i=>title(i.release).toLowerCase().includes(installedQuery.trim().toLowerCase())) as { publisher, release, auto } (`${publisher}:${release.id}`)}
          {const update = $derived(available.find(i => i.publisher === publisher && i.release.id === release.id))}
          <div class="entry" data-row={`${publisher}:${release.id}`}>
          <div class="row">{@render icon(symbol(release))}<div>{title(release)}<small>{details(release)}</small>
            {#if completed === release.id}<small class="ready" role="status">✓ Ready to use</small>{/if}
          </div><small>{size(release.bytes)}</small>{@render options(title(release),`book:${release.id}`)}</div>
          {#if transfer?.id === release.id}{@render progress(transfer)}
          {:else if update}{@render offer(update, true)}{/if}
          {#if editor===`book:${release.id}`}
            <SettingsPage title={title(release)} close={()=>editor=''}>
              <div class="fingerprint">
                {release.summary?.description??''}
                <small>Publisher · {publisher}</small>
                {#each release.summary?.provenance?.licenses??[] as licence}<small>{licence.identifier} {licence.name??''} {licence.attribution??''} {licence.url??''}</small>{:else}<small>Licence unknown · no reuse rights assumed</small>{/each}
              </div>
              <div class="row"><div>Automatic updates<small>Check every 15 minutes. Keep the installed copy until its replacement is verified.</small></div>
                <Switch label={`Automatic updates for ${title(release)}`} checked={auto} disabled={busy || (!auto && preferences.offline)} onCheckedChange={enabled => void run({action:'auto_update',id:release.id,publisher,enabled})} />
              </div>
              <div class="row"><div>{auto ? 'Turn off automatic updates before removing.' : 'Delete the downloaded copy?'}</div><Button disabled={busy || auto} onclick={() => { editor = ''; void run({ action:'remove', id:release.id, publisher }); }}>Remove download</Button></div>
            </SettingsPage>
          {/if}
          </div>
        {/each}
        </div>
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
        {#if pending || queue.length}
          <div class="row"><div>{queue.length + Number(!!pending)} remaining in selection<small>Keep Settings open. Reopen the pack to resume after leaving.</small></div><Button onclick={()=>{queue=[];pending=undefined;}}>Clear queue</Button></div>
        {/if}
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
        <div id="offers" hidden={!browsing}>
          {const restore = $derived(!catalog.visible && !preview.registry_only && preview.title)}
          {#if restore}<div class="row"><div>{preview.title}<small>Local file</small></div><Button disabled={busy} onclick={() => run({ action:'set_local', visible:true })}>Restore</Button></div>{/if}
          {#if Catalogue}<Catalogue bind:this={directory} {catalog} {choices} {offer} {title} {size} bind:source={sourceFilter} bind:kind disabled={busy || preferences.offline || !!pending} start={plan=>{queue=plan.leaves.filter(l=>!l.installed);advance();}}/>{/if}
          {#if !catalog.sources.length}<p><button class="action" onclick={()=>{navigate('sources');editor='add'}}>Add a source</button> to find more collections.</p>{/if}
        </div>
      </section>
      <section id="sources" hidden={active!=='sources'}>
        {#if active==='sources'}
          {#await loadSources()}<p>Opening sources…</p>
          {:then module}<module.default {catalog} {run} {browse} {busy} {refreshing} {error} bind:editor bind:url bind:sourceFilter/>
          {:catch}<p role="alert">Sources unavailable. Reconnect and retry.</p>{/await}
        {/if}
      </section>
    {/if}
    {#if active==='device'}
      <section id="device"><h2>Device information</h2>
        {#await import('./DeviceInfo.svelte')}<p>Reading device…</p>
        {:then module}<module.default {size} {total}/>
        {:catch}<p role="alert">Device information unavailable.</p>{/await}
      </section>
    {/if}
    <section id="model" hidden={active!=='model'}>
      <h2>Models</h2>
      {#if Models}<Models {snapshot} browse={()=>browse('', 'model')} resetSearch={() => stopLoading(true)} {searchBackend} {size} title={collectionName} />{/if}
      {#if modelError}<p role="alert">{modelError}</p>{/if}
    </section>
    {#if battery}
      <section id="power" hidden={active!=='power'}><h2>Power</h2><div class="row">
        {#if battery.state === 'not_present'}<div>Battery<small>No battery connected</small></div>
        {:else}
          <div>Battery<small>{battery.state.charAt(0).toUpperCase() + battery.state.slice(1)}{#if battery.state === 'discharging' && battery.seconds} · About {Math.round(battery.seconds / 60)} minutes remaining{/if}</small></div>
          {battery.state === 'full' ? 100 : battery.percent}%
        {/if}
      </div></section>
    {/if}
    {#if wifi}
      <section id="network" hidden={active!=='network'}><h2>Network</h2><div class="row"><div>Wi-Fi<small>{wifi.state === 'connected' ? 'Connected' : 'Disconnected'}</small></div>{#if wifi.state === 'connected' && wifi.dbm != null}{wifi.dbm} dBm{/if}</div></section>
    {/if}
    <section id="preferences" hidden={active!=='preferences'}>
      <h2>Preferences</h2>
      <div class="row"><div>Offline only<small>Prevent external downloads, source checks and online images in this browser.</small></div><Switch label="Offline only" checked={preferences.offline} disabled={false} onCheckedChange={offline => { if (offline) stopLoading(); save({offline}); }} /></div>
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
  :global(#app:has(.directory)) { padding-bottom:0; container-type:inline-size }
  .directory { display:grid; grid-template-columns:13rem minmax(0,1fr); gap:2rem; margin-top:1.4rem; height:calc(100dvh - 8rem); min-height:20rem }
  aside { display:flex; flex-direction:column; border-right:1px solid var(--line); padding-right:1rem; overflow:auto }
  .capacity { margin-top:auto; padding:1rem .5rem }
  progress { width:100%; height:.6rem; accent-color:var(--accent) }
  .list { min-width:0; min-height:0; display:flex; flex-direction:column }
  .tabs { display:flex; gap:.2rem; padding:.2rem; border-radius:.65rem; background:var(--hover) }
  .tabs button { padding:0 .75rem; min-height:36px; font-weight:400; font-size:.86rem }
  .tabs button[aria-pressed=true] { background:var(--paper); font-weight:600; box-shadow:0 1px 4px #2018001a }
  .heading { flex-wrap:wrap }
  .installed,.entry { content-visibility:auto }
  .entry { contain-intrinsic-block-size:auto 68px }
  #collections:not([hidden]) { display:flex; flex-direction:column; gap:.65rem }
  #offers:not([hidden]) { display:flex; flex-direction:column; flex:1; min-height:12rem }
  .installed { overflow:auto; flex:1; min-height:10rem }
  [hidden] { display:none!important }
  h1,h2 { margin:0; font-weight:600; }
  h1 { font-size:1.7rem; padding-left:.7rem; letter-spacing:-.055em; line-height:1.4; }
  h2 { font-size:1.65rem; letter-spacing:-.035em; line-height:1.25; display:flex; align-items:center; min-height:2.65rem; }
  nav { margin-top:1rem; display:grid; gap:.2rem; }
  nav a { display:flex; gap:.75rem; align-items:center; min-height:44px; padding:.7rem .85rem; color:var(--muted); border-radius:.55rem; text-decoration:none; font-size:.95rem; }
  nav a:hover,.plain:hover { background:var(--hover); color:var(--ink); }
  nav a[aria-current],.action:hover { color:var(--accent); background:var(--selected); font-weight:600; }
  svg { width:1.22rem; height:1.22rem; fill:none; stroke:currentColor; stroke-width:1.65; stroke-linecap:round; stroke-linejoin:round; flex:none; }
  section { overflow:auto; flex:1; min-height:0; scrollbar-width:thin; padding:0 .25rem 1rem }
  .heading,.row { display:flex; align-items:center; justify-content:space-between; gap:.8rem; }
  .row { min-height:4.15rem; padding:.89rem 0; border-bottom:1px solid var(--line); font-size:.975rem; }
  .row > div { flex:1; min-width:0; overflow-wrap:anywhere; }
  .row:last-child { border:0; }
  h3 { display:flex; align-items:center; gap:.55rem; color:var(--muted); margin:1.15rem 0 .25rem; font-size:.78rem; text-transform:uppercase; letter-spacing:.075em; font-weight:600; }
  h3 span { font-variant-numeric:tabular-nums; letter-spacing:normal; }
  .entry { border-bottom:1px solid var(--line); }
  .entry > .row { border:0; }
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
  .fingerprint { overflow-wrap:anywhere; min-width:0; }
  p,small,.notice { color:var(--muted); font-size:.875rem; line-height:1.45; }
  small { display:block; margin-top:.18rem; }
  button { border:0; background:none; font:600 .9rem Allo,sans-serif; min-height:44px; min-width:44px; color:inherit; border-radius:.55rem; cursor:pointer; }
  .plain { display:grid; place-items:center; margin-inline:-.4rem; letter-spacing:.1rem; }
  .action { color:var(--accent); margin-right:-.5rem; padding:0 .5rem; }
  button:disabled { opacity:.5; cursor:default; }
  .notice { position:sticky; top:.5rem; background:var(--paper); padding:.6rem 0; z-index:1; }
  [role=alert] { color:var(--accent); }
  @media(prefers-reduced-motion:no-preference) {
    nav a, button { transition:color .16s,background-color .16s; }
    section:not([hidden]) { animation:enter .16s ease-out }
    .track i { transition:transform .22s ease-out; }
  }
  @keyframes enter {from{opacity:.3; transform:translateY(4px)}}
  @container(max-width:45rem) {
    .directory { grid-template-columns:3.25rem minmax(0,1fr); gap:.6rem; margin-top:.6rem; height:calc(100dvh - 8rem) }
    aside { padding-right:.4rem }
    h1,.capacity,nav span { display:none }
    nav { margin:0 }
    nav a { padding:0; justify-content:center }
    h2 { font-size:1.3rem }
    .row { gap:.45rem; flex-wrap:wrap }
    .row > svg { display:none }
    .tabs button { padding:0 .55rem }
  }
</style>
