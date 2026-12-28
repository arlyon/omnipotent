<script lang="ts">
  import { readUsage, type Bootstrap, type readPreview } from './api.ts';
  import { articleCache } from './offline.svelte.ts';
  import { modelCache, chatFolder } from './model-assets.ts';
  import SettingsPage from './ui/SettingsPage.svelte';
  import Button from './ui/Button.svelte';
  type Release=Bootstrap['catalog']['installed'][number]['release'];
  let {catalog,preview,size,title,snapshot,total,used,manage,browse}: {
    catalog:Bootstrap['catalog']; preview:NonNullable<Awaited<ReturnType<typeof readPreview>>>;
    size:(n:number,precision?:number)=>string; title:(r:Release)=>string;
    snapshot:string|undefined; total:number; used:number; manage:(key:string)=>void; browse:()=>void;
  }=$props();
  let usage=$state<Awaited<ReturnType<typeof readUsage>>>();
  let failed=$state(false);
  let category=$state(''), selected=$state('');
  $effect(()=>{
    if(!snapshot) return;
    const controller=new AbortController();
    usage=undefined; failed=false;
    void readUsage(controller.signal).then(data=>{if(!controller.signal.aborted) usage=data;})
      .catch(()=>{if(!controller.signal.aborted) failed=true;});
    return ()=>controller.abort();
  });
  function group(r:Release) {
    switch(r.summary?.kind){
      case 'map': case 'terrain': return 'Maps & terrain';
      case 'model': return 'AI models';
      case 'book': return 'Books';
      case 'pack': return 'Packs';
      case 'article': case 'articles': case 'reference': return 'Reference';
      default: return usage?.bundles.some(b=>b.id===r.id && b.generation===r.generation)?'Reference':'Other collections';
    }
  }
  const files=$derived([
    ...(catalog.visible && preview.id && preview.bytes!=null ? [{id:preview.id,key:'local',group:'Reference',title:preview.title??preview.id,bytes:preview.bytes,generation:preview.generation}] : []),
    ...catalog.installed.map(({release:r})=>({id:r.id,key:`book:${r.id}`,group:group(r),title:title(r),bytes:r.bytes,generation:r.generation})),
  ].sort((a,b)=>b.bytes-a.bytes));
  const groups=$derived.by(()=>{
    const totals=new Map<string,number>();
    for(const f of files) totals.set(f.group,(totals.get(f.group)??0)+f.bytes);
    return [...totals].sort((a,b)=>b[1]-a[1]);
  });
  const other=$derived(Math.max(0,used-files.reduce((n,f)=>n+f.bytes,0)-catalog.partial));
  const file=$derived(files.find(f=>f.key===selected));
  const bundle=$derived(usage?.bundles.find(b=>b.id===file?.id && b.generation===file.generation && b.bytes===file.bytes));
  async function cacheBytes(name:string){
    if(!await caches.has(name)) return 0;
    const cache=await caches.open(name);
    let bytes=0;
    for(const key of await cache.keys()) bytes+=(await (await cache.match(key))?.blob())?.size??0;
    return bytes;
  }
  async function chatBytes(){
    const root=await navigator.storage.getDirectory();
    let folder;
    try {folder=await root.getDirectoryHandle(chatFolder);}
    catch(error){if(error instanceof DOMException && error.name==='NotFoundError')return 0;throw error;}
    let bytes=0;
    for await(const entry of folder.values()) {
      if(entry.kind==='file') bytes+=(await (await folder.getFileHandle(entry.name)).getFile()).size;
    }
    return bytes;
  }
  const cachesByType=[['Search model',cacheBytes(modelCache)],['Chat models',chatBytes()],['Saved articles',cacheBytes(articleCache)]] as const;
</script>
<div class="row"><strong>{size(used)} used of {size(total)}</strong><small>{size(catalog.free,2)} free</small></div>
<div class="bar" aria-hidden="true">
  {#each groups as [label,bytes],i}<i style:--i={i} style:flex={bytes} title={label}></i>{/each}
  <i class="system" style:flex={other+catalog.partial}></i><span style:flex={catalog.free}></span>
</div>
<h3>Collections · {files.length}</h3>
{#each groups as [label,bytes],i}
  <button onclick={()=>category=label}><i style:--i={i}></i>{label}<small>{size(bytes)} ›</small></button>
{:else}
  <p>No collections installed on this storage.</p><Button onclick={browse}>Browse collections</Button>
{/each}
{#if category && !file}
  <SettingsPage title={category} close={()=>category=''}>
    {#each files.filter(f=>f.group===category) as f}
      <button onclick={()=>selected=f.key}>{f.title}<small>{size(f.bytes)} ›</small></button>
    {/each}
  </SettingsPage>
{:else if file}
  {const current=$derived(file)}
  <SettingsPage title={file.title} close={()=>selected=''}>
    <p>Generation {file.generation} · {size(file.bytes)}</p>
    <Button onclick={()=>manage(current.key)}>Manage collection</Button>
    {#if bundle}
      {const s=$derived(bundle.sections)}
      <h3>Technical details</h3>
      <p>{bundle.articles.toLocaleString()} articles · {bundle.rows.toLocaleString()} vectors</p>
      <dl>
        <dt>Article content</dt><dd>{size(s.records)}</dd>
        <dt>Search index</dt><dd>{size(s.routing+s.codebooks+s.codes+s.vectors+s.norms)}</dd>
        <dt>Routing and centroids</dt><dd>{size(s.routing)}</dd>
        <dt>Codebooks</dt><dd>{size(s.codebooks)}</dd>
        <dt>Vector codes</dt><dd>{size(s.codes)}</dd>
        <dt>Reranking vectors</dt><dd>{size(s.vectors)}</dd>
        <dt>Vector norms</dt><dd>{size(s.norms)}</dd>
        <dt>Passage mappings</dt><dd>{size(s.mappings)}</dd>
        <dt>Header and article directory</dt><dd>{size(s.directory)}</dd>
        <dt>Compression dictionary</dt><dd>{size(s.dictionary)}</dd>
      </dl>
    {:else if failed}<p>Technical details unavailable.</p>{/if}
  </SettingsPage>
{/if}
{#if other}
  <div class="row"><i class="system"></i>{catalog.flash?'System & allocations':'Other disk usage'}<small>{size(other)}</small></div>
  {#if catalog.flash}<dl><dt>Includes firmware</dt><dd>{size(catalog.flash.firmware)}</dd><dt>Reserved</dt><dd>{size(catalog.flash.reserved)}</dd></dl>{/if}
{/if}
<h3>This browser</h3>
<p>Cached copies are separate from device collections.</p>
<dl>{#each cachesByType as [name,bytes]}<dt>{name}</dt><dd>{#await bytes}…{:then n}{size(n)}{:catch}Unavailable{/await}</dd>{/each}</dl>
<style>
  .row,button{display:flex;align-items:center;gap:.7rem;min-height:3.2rem;overflow-wrap:anywhere}
  button{border:none;border-bottom:1px solid var(--line);width:100%;cursor:pointer;color:inherit;background:none;font:inherit;text-align:left;padding:0}
  button:hover{color:var(--accent)}small,p,dl{color:var(--muted);font-size:.875rem}small{flex:none;margin-left:auto}
  i{width:.6rem;height:.6rem;flex:none;border-radius:50%;background:oklch(59% .12 calc(155 + var(--i)*78))}i.system{background:var(--muted)}
  .bar{display:flex;height:.7rem;border-radius:1rem;background:var(--line);overflow:hidden}.bar i{width:0;height:100%;border-radius:0}
  dl{display:grid;grid-template-columns:1fr auto;gap:.5rem 1rem}dd{text-align:right;color:var(--ink);margin:0;font-variant-numeric:tabular-nums}h3{font-size:1rem;margin:1.5rem 0 .5rem}
</style>
