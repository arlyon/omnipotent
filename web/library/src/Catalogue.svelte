<script lang="ts">
  import type { Snippet } from 'svelte';
  import SettingsPage from './ui/SettingsPage.svelte';
  import { discover, exportPack, planInstall, type Bootstrap, type Member } from './api.ts';
  import Button from './ui/Button.svelte';
  import Input from './ui/Input.svelte';
  import { coverageItems, layerMatches, summaryOf } from './coverage.ts';

  type Catalog = Bootstrap['catalog'];
  type Offer = Catalog['available'][number];
  type Plan = Awaited<ReturnType<typeof planInstall>>;
  let { catalog, choices, offer, title, size, source = $bindable(), kind = $bindable(), disabled, start } : {
    catalog: Catalog; choices: Offer[]; offer: Snippet<[Offer]>;
    title: (r:Offer['release']) => string; size:(bytes:number)=>string;
    source:string; kind:string; disabled:boolean; start:(plan:Plan)=>void;
  } = $props();
  const key = (m:Member) => `${m.publisher}:${m.id}`;
  const ref = (o:Pick<Offer,'publisher'|'release'>):Member => ({publisher:o.publisher,id:o.release.id});
  const match = (o:Pick<Offer,'publisher'|'release'>, m:Member) => o.publisher===m.publisher && o.release.id===m.id;
  const unique = (values:string[]) => [...new Set(values.filter(Boolean))].sort();
  const summaries = $derived(choices.flatMap(o=>o.release.summary ? [o.release.summary] : []));
  let geography=$state(false), plannedLayer=$state('');
  let CoverageBrowser=$state<typeof import('./CoverageBrowser.svelte').default>();
  $effect(()=>{if(geography && !CoverageBrowser) void import('./CoverageBrowser.svelte').then(m=>CoverageBrowser=m.default).catch(()=>error='Could not open places. Reload to retry.');});
  let query=$state(''), language=$state(''), tag=$state(''), publisher=$state(''), capability=$state(''), sort=$state('name'), fits=$state(false);
  let matches=$state<Set<string>>(), error=$state(''), loading=$state(false);
  let selected=$state<Member[]>([]), plan=$state<Plan>(), creating=$state(false), planning=$state(false);
  let name=$state(''), id=$state(''), description=$state('');
  let revision=0;
  let filtering=$state(false), selecting=$state(false), detail=$state<string>();
  let scroll=$state(0), height=$state(0);
  let viewport=$state<HTMLDivElement>();
  const rowHeight=68;
  const first=$derived(Math.max(0,Math.floor(scroll/rowHeight)-2));
  const last=$derived(Math.ceil((scroll+height)/rowHeight)+2);
  const inspected=$derived(choices.find(item=>key(ref(item))===detail));
  // When a download leaves Browse, forget the dialog too. Cancelling it
  // later must not reopen a modal inside a hidden Settings destination.
  $effect(()=>{if(detail && !inspected) detail=undefined;});
  const facets=$derived([source,tag,kind,language,capability,publisher,fits].filter(Boolean).length);
  function clear(){source=tag=kind=language=capability=publisher='';fits=false;}
  export function resetSearch(){clear(); query='';}
  $effect(()=>{ void query; void sort; void source; void tag; void kind; void language; void capability; void publisher; void fits; if(viewport) viewport.scrollTop=0; });
  const snapshot=$derived(JSON.stringify(choices.map(o=>[o.publisher,o.release.sha256,o.required])));
  $effect(()=>{
    const filter={query,kind,language,subject:tag,tag:'',geography:'',publisher,source,capability,fits};
    void snapshot;
    const pages=catalog.pages;
    error=''; matches=undefined; loading=false;
    if (!Object.values(filter).some(Boolean)) return;
    const controller=new AbortController();
    loading=true;
    const timer=setTimeout(async()=>{
      try {
        const rows=await discover(filter,controller.signal,pages);
        if (!controller.signal.aborted) matches=new Set(rows.map(key));
      } catch(e) { if(!controller.signal.aborted) error=String(e); }
      finally { if(!controller.signal.aborted) loading=false; }
    },150);
    return ()=>{clearTimeout(timer);controller.abort();};
  });
  const results=$derived(choices.filter(o=>!matches || matches.has(key(ref(o)))).sort((a,b)=>{
    const x=a.release,y=b.release;
    if(sort==='size') return x.bytes-y.bytes;
    if(sort==='date') return (y.summary?.provenance?.revision?.modified??'').localeCompare(x.summary?.provenance?.revision?.modified??'');
    return title(x).localeCompare(title(y));
  }));
  function select(m:Member){
    selected=selected.some(v=>key(v)===key(m))?selected.filter(v=>key(v)!==key(m)):[...selected,m];
    plan=undefined; revision++;
  }
  async function review(members:Member[], layer=''){
    const current=++revision;
    plan=undefined; error='';
    if(!members.length) return;
    planning=true; plannedLayer=layer;
    try {
      let next=await planInstall(members);
      // Resolve packs on the device first: it alone verifies trust, cycles,
      // conflicting pins and allocation. Layer selection uses those leaves.
      if(layer && !next.missing.length && !next.leaves.some(l=>l.blocked)) {
        const items=coverageItems(catalog);
        if(next.leaves.some(l=>!items.some(item=>match(item,l) && item.release.sha256===l.sha256))) throw new Error('Catalogue changed. Refresh before choosing a layer.');
        const leaves=next.leaves.filter(l=>items.some(item=>match(item,l) && layerMatches(item,layer)));
        if(!leaves.length) throw new Error('No collections provide the selected layer.');
        next=await planInstall(leaves.map(({publisher,id})=>({publisher,id})));
      }
      if(current===revision) {detail=undefined;plan=next;}
    }
    catch(e){if(current===revision) error=`Cannot resolve selection. Check for circular references or conflicting releases. ${e}`;}
    finally {if(current===revision) planning=false;}
  }
  function availableOnly(exclude?:Plan['leaves'][number]) {
    if (plan) void review(plan.leaves.filter(l=>l!==exclude && !l.blocked).map(({publisher,id})=>({publisher,id})),plannedLayer);
  }
  async function save(){
    try {
      const hex=await exportPack({id,title:name,description,members:selected});
      const bytes=new Uint8Array(hex.length/2);
      for(let i=0;i<bytes.length;i++) bytes[i]=parseInt(hex.slice(2*i,2*i+2),16);
      const link=document.createElement('a');
      link.href=URL.createObjectURL(new Blob([bytes],{type:'application/octet-stream'}));
      link.download=`${id}.omnibin`; link.click();
      setTimeout(()=>URL.revokeObjectURL(link.href),0);
      creating=false;
    } catch(e){error=`Could not export pack. ${e}`;}
  }
</script>
<div class="browse">
  <div class="destinations" role="group" aria-label="Catalogue view"><button aria-pressed={!geography} onclick={()=>geography=false}>All collections</button><button aria-pressed={geography} onclick={()=>geography=true}>Places & packs</button></div>
  {#if planning}<small role="status">Checking trusted members, remaining bytes and storage…</small>{/if}
  {#if error}<p role="alert">{error}</p>{/if}
  <div class="destination" hidden={!geography}>{#if CoverageBrowser}<CoverageBrowser {catalog} {title} {size} {review}/>{:else}<p>Opening places…</p>{/if}</div>
  <div class="destination" hidden={geography}>
  <div class="tools"><Input type="search" aria-label="Search collections" placeholder="Search collections" bind:value={query}/>
    <Button onclick={()=>filtering=true}>Filters{facets?` · ${facets}`:''}</Button>
  </div>
  {#if filtering}<SettingsPage title="Filter collections" close={()=>filtering=false}>
  <div class="filters">
    <select aria-label="Source" bind:value={source}><option value="">All sources</option>{#each catalog.sources as s}<option value={s.url}>{s.url===catalog.native?.url?'Central':s.url}</option>{/each}</select>
    <select aria-label="Subject" bind:value={tag}><option value="">All subjects</option>{#each unique(summaries.flatMap(s=>s.subjects??[])) as t}<option>{t}</option>{/each}</select>
    <select aria-label="Content type" bind:value={kind}><option value="">All types</option>{#each unique([kind,...summaries.flatMap(s=>[s.kind,...s.contents??[]])]) as t}<option>{t}</option>{/each}</select>
    <select aria-label="Capability" bind:value={capability}><option value="">All capabilities</option>{#each unique(summaries.flatMap(s=>s.capabilities??[])) as t}<option>{t}</option>{/each}</select>
    <select aria-label="Language" bind:value={language}><option value="">All languages</option>{#each unique(summaries.map(s=>s.provenance?.language??'')) as t}<option>{t}</option>{/each}</select>
    <select aria-label="Publisher" bind:value={publisher}><option value="">All publishers</option>{#each unique(choices.map(o=>o.publisher)) as t}<option value={t}>{t===catalog.native?.publisher?'Omnipotent':t.slice(0,12)}</option>{/each}</select>
    <select aria-label="Sort by" bind:value={sort}><option value="name">Name</option><option value="size">Smallest first</option><option value="date">Newest data</option></select>
    <label><input type="checkbox" bind:checked={fits}/> Fits device</label>
    <div class="actions"><Button onclick={clear}>Reset</Button><Button class="primary" onclick={()=>filtering=false}>Show results</Button></div>
  </div>
  </SettingsPage>{/if}
  <div class="count"><small role="status">{loading?'Searching…':`${results.length.toLocaleString()} available`}</small>
    {#if facets}<button onclick={clear}>Clear filters</button>{/if}
    <button onclick={()=>{selecting=!selecting;selected=[];revision++}}>{selecting?'Cancel':'Select'}</button>
  </div>
  {#if selecting && catalog.installed.length}
    <Button onclick={()=>creating=true}>Include installed collections</Button>
  {/if}
  {#if creating}
    <SettingsPage title="Create pack" close={()=>creating=false}>
      <h3>Installed collections</h3>
      {#each catalog.installed as item}
        <div><label><input type="checkbox" checked={selected.some(m=>match(item,m))} onchange={()=>select(ref(item))}/> {title(item.release)}</label></div>
      {/each}
      {#if error}<p role="alert">{error}</p>{/if}
      <form onsubmit={e=>{e.preventDefault();void save();}}>
        <label>Pack name <input required bind:value={name}/></label>
        <label>Collection ID <input required pattern={'[a-z][a-z0-9\\-]{0,63}'} bind:value={id}/></label>
        <label>Description <input bind:value={description}/></label>
        <small>References only. No collection contents or signing keys are exported.</small>
        <Button type="submit" disabled={!selected.length}>Export OMNIBIN</Button>
      </form>
    </SettingsPage>
  {/if}
  {#if selected.length}
    <div class="actions">{selected.length} selected <Button onclick={()=>review(selected)}>Review downloads</Button><Button onclick={()=>creating=true}>Create pack</Button><Button onclick={()=>{selected=[];plan=undefined;revision++;creating=false;}}>Clear</Button></div>
  {/if}
  <div class="viewport" bind:this={viewport} bind:clientHeight={height} onscroll={()=>scroll=viewport?.scrollTop??0}>
    <div style:height={`${results.length*rowHeight}px`}>
      <div style:transform={`translateY(${first*rowHeight}px)`}>
        {#each results.slice(first,last) as item (key(ref(item)))}
          {const r=$derived(item.release)}
          <div class="entry" data-row={key(ref(item))} style:height={`${rowHeight}px`}>
            {#if selecting}<input type="checkbox" aria-label={`Select ${title(r)}`} checked={selected.some(m=>match(item,m))} onchange={()=>select(ref(item))}/>{/if}
            <button class="record" onclick={()=>selecting?select(ref(item)):detail=key(ref(item))}>
              <span>{title(r)}<small>{r.summary?.kind??'Collection'} · {item.source===catalog.native?.url?'Omnipotent Central':item.source?.replace(/^https?:\/\//,'')??item.publisher}</small></span>
              <small>{r.summary?.kind==='pack'?`${r.summary.count} members`:size(r.bytes)}</small> ›
            </button>
          </div>
        {/each}
      </div>
    </div>
    {#if !results.length&&!loading}<p>{kind==='model' && facets===1 && !query ? 'No more models available. Check Sources for a registry with models.' : 'No collections match these filters.'}</p>{/if}
  </div>
  </div>
  {#if plan}
    <SettingsPage title="Installation plan" close={()=>plan=undefined}>
    <section aria-label="Installation plan">
      {#if plannedLayer}<small>{plannedLayer==='both'?'Maps + terrain':plannedLayer==='terrain'?'Terrain only':'Maps only'}{plan.missing.length || plan.leaves.some(l=>l.blocked)?' · layer selection pending: resolve unavailable sources or review available items first. This preview still includes all members.':''}</small>{/if}
      <strong>{plan.leaves.length} collections · {size(plan.download)} to download</strong>
      <small>{size(plan.required)} additional storage · {size(catalog.free-catalog.queue.reserved)} after queue</small>
      {#each plan.leaves as leaf}
        {const item = $derived(catalog.available.find(o=>match(o,leaf)))}
        <label><input type="checkbox" checked disabled={leaf.installed || !leaf.bytes} onchange={()=>availableOnly(leaf)}/> {item?title(item.release):leaf.id} · {leaf.installed?'Installed':leaf.blocked?'Unavailable':!leaf.bytes?'Queued':size(leaf.bytes)}</label>
      {/each}
      {#each plan.missing as m}<p>Missing: {m.id} · publisher {m.publisher}. Add a trusted source and review again.</p>{/each}
      {#if (plan.missing.length || plan.leaves.some(l=>l.blocked)) && plan.leaves.some(l=>!l.installed && !l.blocked)}
        <Button onclick={()=>availableOnly()}>Review available items only</Button>
      {/if}
      {#if plan.required>catalog.free-catalog.queue.reserved}<p>Not enough free space for this selection.</p>{/if}
      <div class="actions"><Button disabled={disabled || !plan.fits || !!(plannedLayer && (plan.missing.length || plan.leaves.some(l=>l.blocked))) || !plan.leaves.some(l=>!l.installed && l.bytes)} onclick={()=>{if(plan) start(plan);plan=undefined;}}>Download remaining</Button><Button onclick={()=>plan=undefined}>Dismiss</Button></div>
    </section></SettingsPage>
  {/if}
  {#if inspected}
    {const item=$derived(inspected)}
    {const r=$derived(item.release)}
    {const s=$derived(r.summary)}
    <SettingsPage title={title(r)} close={()=>detail=undefined}>
        {#if s?.kind==='pack'}<Button onclick={()=>review([ref(item)])}>Review pack</Button>{:else}{@render offer(item)}{/if}
        {#if error}<p role="alert">{error}</p>{/if}
        {#if s?.description}<p>{s.description}</p>{/if}
        <dl>
          {#if s?.creator}<dt>Creator</dt><dd>{s.creator}</dd>{/if}
          {#if s?.provenance?.language}<dt>Language</dt><dd>{s.provenance.language}</dd>{/if}
          {#if s?.search}<dt>Semantic search</dt><dd>{s.search.embedding_model} · {s.search.revision}. You can install and read this collection without the encoder.</dd>{/if}
          {#if s}<dt>Subjects</dt><dd>{(summaryOf(item)?.subjects??[]).join(', ') || 'Not supplied'}</dd>{/if}
          {#if summaryOf(item)?.geography?.length}<dt>Geography</dt><dd>{summaryOf(item)?.geography?.join(' · ')}</dd>{/if}
          {#if s?.contents?.length}<dt>Contents</dt><dd>{s.count} · {s.contents.join(', ')}</dd>{/if}
          {#if s?.capabilities?.length}<dt>Capabilities</dt><dd>{s.capabilities.join(' · ')}</dd>{/if}
          {#if s?.provenance?.revision}<dt>Revision</dt><dd>{s.provenance.revision.modified??s.provenance.revision.id}</dd>{/if}
          {#each s?.maps??[] as map}
            {const [w,south,e,n]=$derived(map.bounds_e7.map(n=>n/1e7))}
            <dt>Coverage</dt><dd>
              <svg viewBox="-180 -90 360 180" aria-label="Coverage in longitude and latitude" role="img">
                <path d="M-180 0H180M0 -90V90" stroke="currentColor" opacity=".4"/>
                <rect x={w} y={-n} width={(e<w?180:e)-w} height={n-south} fill="var(--accent)"/>
                {#if e<w}<rect x="-180" y={-n} width={e+180} height={n-south} fill="var(--accent)"/>{/if}
              </svg>
              {w}, {south} → {e}, {n} · zoom {map.min_zoom}–{map.max_zoom}</dd>
          {/each}
          {#each s?.members??[] as m}<dt>{m.id}</dt><dd>{m.publisher}</dd>{/each}
          <dt>Publisher</dt><dd>{item.publisher}</dd>
          <dt>Sources</dt><dd>{catalog.available.filter(o=>match(o,ref(item))&&o.release.sha256===r.sha256).map(o=>o.source).join(', ')}</dd>
          {#if s?.provenance?.origin_uri}<dt>Original source</dt><dd>{s.provenance.origin_uri}</dd>{/if}
          <dt>Licences</dt><dd>{#each s?.provenance?.licenses??[] as l}<div>{l.name??l.identifier} {l.url??''} {l.attribution??''}</div>{:else}Unknown · no reuse rights assumed{/each}</dd>
        </dl>
    </SettingsPage>
  {/if}
</div>
<style>
  .destination{display:flex;flex-direction:column;flex:1;min-height:0}.destination[hidden]{display:none}
  .destinations{display:flex;gap:1rem;border-bottom:1px solid var(--line);margin-bottom:.8rem}.destinations button{min-height:44px;color:var(--muted);border-bottom:2px solid transparent}.destinations button[aria-pressed=true]{color:var(--accent);border-color:var(--accent)}
  svg{display:block;width:min(100%,15rem);background:var(--hover);border:1px solid var(--line)}
  .browse{display:flex;flex-direction:column;flex:1;min-height:0;overflow-wrap:anywhere}
  .filters, .actions,.tools,.count {display:flex;flex-wrap:wrap;gap:.55rem;align-items:center;font-size:.875rem}
  .tools,.count {flex-wrap:nowrap;justify-content:space-between}.tools :global(input){flex:1;min-width:0}
  .count small{margin-right:auto}.count button{color:var(--accent);min-height:42px}
  button{font:inherit;color:inherit;border:0;background:none;cursor:pointer;padding:0}
  .viewport{min-height:0;flex:1;overflow:auto;overscroll-behavior:contain;scrollbar-width:thin;border-top:1px solid var(--line)}
  .entry,.record{display:flex;align-items:center;gap:.7rem}
  .record{text-align:left;width:100%;height:100%;min-width:0;padding:0 .4rem}
  .record:hover{background:var(--hover)}.record span,.record span small{flex:1;min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;display:block}.record>small{flex:none}
  .record:focus-visible{outline-offset:-3px!important}.filters select{flex:1 1 12rem}.actions{padding:.4rem 0}
  select,form input {font:inherit;min-height:2.6rem;min-width:0;max-width:100%;background:var(--hover);color:inherit;border:1px solid var(--line);border-radius:.5rem;padding:.45rem}
  input[type=checkbox]{accent-color:var(--accent);width:1.1rem;height:1.1rem;flex:none}
  .entry{border-bottom:1px solid var(--line);box-sizing:border-box}
  dl{display:grid;grid-template-columns:auto 1fr;gap:.55rem 1rem}dt,small{color:var(--muted)}dd{margin:0;min-width:0}
  section,form{display:grid;gap:.5rem;border-radius:.6rem;background:var(--hover);padding:1rem;margin:.7rem 0}form label{display:grid;gap:.3rem}
</style>
