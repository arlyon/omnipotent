<script lang="ts">
  import { onDestroy } from 'svelte';
  import { deviceFetch } from '../../shared/device.ts';
  import Button from './ui/Button.svelte';
  import SettingsPage from './ui/SettingsPage.svelte';
  import { preferences, change, inference } from './preferences.svelte.ts';
  import { modelFiles, modelCache, modelBytes, modelPath, modelRevision, type ModelFile } from './model-assets.ts';
  import { archiveKey, createModelLoader, supportsSearch, type InstalledModel } from './model-loader.ts';
  import { cacheKey, chatChoices, chatDirectory, chatSpec, installedModels, weights } from './model-library.ts';

  let { snapshot, resetSearch, searchBackend, size, title, browse }: {
    browse: () => void;
    snapshot?: string; resetSearch: () => void; searchBackend: string;
    size: (bytes: number) => string; title: (id: string) => string;
  } = $props();
  type Role = 'embedding' | 'chat';
  const names = Object.keys(modelFiles) as ModelFile[];
  let models = $state.raw<InstalledModel[]>([]);
  let error = $state('');
  let discoveryError = $state(false);
  let checking = $state(true);
  let job = $state<Role>();
  let picker = $state<Role>();
  let draft = $state('');
  let progress = $state('');
  let controller: AbortController | undefined;
  let cached = $state({ embedding: false, chat: false });
  let refresh = $state(0);
  const search = $derived(models.filter(supportsSearch));
  const chat = $derived(models.flatMap(chatChoices));
  const unsupported = $derived(models.filter(m => !supportsSearch(m) && !chatChoices(m).length));
  function label(m: InstalledModel) {
    const name = title(m.collection);
    return `${name === m.collection ? name : `${name} · ${m.collection}`} · v${m.generation}`;
  }
  const choices = $derived({
    embedding: search.map(m => ({ value: archiveKey(m), label: label(m), bytes:modelBytes })),
    chat: chat.map(c => ({ value: c.value, label: `${c.quantization} · ${label(c.model)}`, bytes:c.file.bytes })),
  });
  const spec = $derived.by(() => {
    try { return chatSpec(preferences.chat); } catch { return; }
  });
  const roles = ['embedding', 'chat'] as const;
  const disabled = $derived(!!job || inference.busy);
  onDestroy(() => controller?.abort());

  $effect(() => {
    snapshot; refresh;
    const request = new AbortController();
    checking = true;
    void installedModels(request.signal).then(items => {
      if (!request.signal.aborted) { models = items; discoveryError = false; }
    }).catch(() => {
      if (!request.signal.aborted) { models = []; discoveryError = true; }
    }).finally(() => { if (!request.signal.aborted) checking = false; });
    return () => request.abort();
  });

  async function localCopies(selection: string) {
    const cache = typeof caches !== 'undefined' && await caches.has(modelCache) ? await caches.open(modelCache) : undefined;
    const embedding = !!cache && (await Promise.all(names.map(async name => {
      const hit = await cache.match(new URL(`${modelPath}/${name}`, location.origin));
      return hit && (await hit.blob()).size === modelFiles[name].bytes;
    }))).every(Boolean);
    const dir = await chatDirectory();
    let chat = false;
    if (dir) {
      try {
        const file = await dir.getFileHandle(cacheKey(selection));
        chat = (await file.getFile()).size === chatSpec(selection).size;
      } catch (cause) {
        if (!(cause instanceof DOMException && cause.name === 'NotFoundError')) throw cause;
      }
    }
    return { embedding, chat };
  }
  $effect(() => {
    refresh; searchBackend; inference.backend;
    const selection = preferences.chat;
    let current = true;
    void localCopies(selection).then(state => { if (current) cached = state; })
      .catch(() => { if (current) error = 'Could not inspect browser storage.'; });
    return () => current = false;
  });

  function select(role: Role, value: string) {
    if (disabled || preferences[role] === value) return;
    error = change({ [role]: value }) ? '' : 'Selection applies only until this page is reloaded.';
    if (role === 'embedding') resetSearch();
    else { cached.chat = false; inference.backend = ''; }
  }

  async function manage(role: Role) {
    if (disabled) return;
    const request = controller = new AbortController();
    const remove = cached[role];
    job = role;
    progress = remove ? 'Clearing…' : 'Downloading…';
    error = '';
    try {
      if (role === 'embedding') {
        if (typeof caches === 'undefined') throw new Error('Cache Storage is not available.');
        if (remove) await caches.delete(modelCache);
        else {
          const asset = createModelLoader({ origin: location.origin, source: preferences.embedding,
            cache: await caches.open(modelCache),
            request: (url, init) => deviceFetch(url, { ...init, signal: request.signal }),
            progress: (loaded, total) => progress = `Downloading · ${Math.floor(loaded / total * 100)}%`,
          });
          for (const name of names) await asset(name);
        }
      } else if (remove) {
        await (await chatDirectory())?.removeEntry(cacheKey(preferences.chat));
      } else {
        if (!await chatDirectory(true)) throw new Error('Private file storage is not available.');
        await weights(preferences.chat, request.signal, message => progress = message);
      }
      cached = await localCopies(preferences.chat);
      if (cached[role] === remove) throw new Error('Browser storage could not be updated. Check available space.');
    } catch (cause) {
      if (!request.signal.aborted) error = cause instanceof Error ? cause.message : 'Could not update browser storage.';
    } finally { job = undefined; }
  }
</script>

<p>Choose installed models for this browser. Clearing the cache keeps the originals on the device.</p>
<Button onclick={browse}>Browse models</Button>
{#each roles as role}
  {const embedding = $derived(role === 'embedding')}
  {const selected = $derived(preferences[role])}
  {const missing = $derived(selected && !choices[role].some(item => item.value === selected))}
  {const installed = $derived(selected ? !missing : embedding ? search.length > 0 : chat.some(c => c.file.path === spec?.fileName))}
  {const backend = $derived(embedding ? searchBackend : inference.backend)}
  <div class="model">
    {const name=$derived(embedding ? 'Search embeddings' : 'Summaries & chat')}
    <div class="info"><strong>{name}</strong>
      <Button id={`model-${role}`} aria-label={`Change ${name}`} disabled={disabled || checking} onclick={()=>{picker=role;draft=selected}}>Change →</Button>
    </div>
    {#if picker===role}
      <SettingsPage title={name} close={()=>picker=undefined}>
        <p>{embedding ? 'Only models compatible with the search index are listed.' : 'Used for AI overviews, article summaries and conversations.'}</p>
        <label><input type="radio" name={role} value="" bind:group={draft}/><span>Automatic<small>{embedding?'EmbeddingGemma 2 · Q4':'LFM2.5 1.2B · Q4_K_M'}</small></span></label>
        {#each choices[role] as choice}
          <label><input type="radio" name={role} value={choice.value} bind:group={draft}/><span>{choice.label}<small>On device · {size(choice.bytes)}</small></span></label>
        {:else}<p>No other compatible models installed.</p>{/each}
        <Button class="primary" disabled={disabled || checking || (!!draft&&!choices[role].some(c=>c.value===draft))} onclick={()=>{select(role,draft);picker=undefined}}>Use selected model</Button>
      </SettingsPage>
    {/if}
    <div class="info">
      <div>
        {#if !selected}Automatic · {:else}{selected.split('/')[0]} · {/if}
        {#if embedding}EmbeddingGemma 2 · Q4 · {size(modelBytes)}{:else if spec}LFM2.5 1.2B · {spec.quantization} · {size(spec.size)}{/if}
        <small>{checking ? 'Checking device…' : installed ? 'Installed on device' : discoveryError ? 'Device unavailable' : 'Not installed'} · {cached[role] ? 'Saved in browser' : 'Not cached'}{backend ? ` · ${backend}` : ''}</small>
      </div>
      {#if job === role}<small role="status">{progress}</small><Button onclick={() => controller?.abort()}>Cancel</Button>
      {:else if cached[role] || installed}
        {const action = $derived(cached[role] ? 'Clear cache' : 'Save in browser')}
        <Button aria-label={`${action} · ${embedding ? 'Search embeddings' : 'Summaries & chat'}`} disabled={disabled || checking} onclick={() => manage(role)}>{action}</Button>
      {/if}
    </div>
    {#if missing && !checking && !cached[role]}<small role="alert">Choose an installed model or switch to Automatic.</small>{/if}
  </div>
{/each}
{#if unsupported.length}
  <strong>Other installed models</strong>
  {#each unsupported as item}
    <small>{title(item.collection)} — {item.revision === modelRevision ? 'Required search files are missing or incompatible.' : 'No compatible browser runtime or search index.'}</small>
  {/each}
{/if}
{#if discoveryError || error}<p role="alert">{error || 'Could not check installed models.'} <Button onclick={() => { error = ''; refresh++; }}>Retry</Button></p>{/if}

<style>
  p, small { color: var(--muted); }
  small { display: block; font-size: .88rem; margin-top: .2rem; overflow-wrap: anywhere; }
  .model { padding: 1rem 0 1.35rem; border-bottom: 1px solid var(--line); }
  label { display:flex; align-items:center; gap:.7rem; padding:1rem; border:1px solid var(--line); border-radius:.65rem; margin-bottom:.8rem; cursor:pointer }
  label:has(:checked){ border-color:var(--accent); background:var(--selected) }
  input { accent-color:var(--accent); flex:none; width:1.1rem; height:1.1rem }
  .info { overflow-wrap:anywhere; margin-bottom:.6rem }
  .info { display: flex; flex-wrap: wrap; gap: .6rem; align-items: center; justify-content: space-between; font-size: .95rem; }
  [role=alert] { color: var(--accent); }
</style>
