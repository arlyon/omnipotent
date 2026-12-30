<script lang="ts">
  import type { Member } from './api.ts';
  import { coverageItems, coverageStates, geographicItems, memberKey, memberOf, summaryOf, layerMatches, type Catalog, type CoverageItem } from './coverage.ts';
  import Button from './ui/Button.svelte';
  let { catalog, title, size, review }: { catalog: Catalog; title: (r: CoverageItem['release']) => string; size: (n: number) => string; review: (members: Member[], layer: string) => void } = $props();
  let page = $state(0);
  let area = $state(''), layer = $state('both'), query = $state('');
  let path = $state<CoverageItem[]>([]), selected = $state<Member[]>([]);
  const all = $derived(coverageItems(catalog));
  const geographic = $derived(geographicItems(all));
  const byKey = $derived(new Map(all.map(item=>[memberKey(memberOf(item)),item])));
  const statusOf = $derived(coverageStates(catalog));
  const areas = $derived([...new Set(geographic.flatMap(item => summaryOf(item)?.geography ?? []))].sort());
  const current = $derived(path.at(-1));
  const members = $derived(current?.release.summary?.members);
  const rows = $derived((members ? members.map(m => byKey.get(memberKey(m))).filter((item): item is CoverageItem => !!item) : geographic)
    .filter(item => (!area || summaryOf(item)?.geography?.includes(area)) && (!query || `${title(item.release)} ${summaryOf(item)?.geography?.join(' ') ?? ''}`.toLowerCase().includes(query.toLowerCase())) && (item.release.summary?.kind === 'pack' || layerMatches(item, layer)))
    .sort((a,b) => title(a.release).localeCompare(title(b.release))));
  const pageSize = 24;
  $effect(()=>{void query; void area; void layer; void current; page=0;});
  const pages = $derived(Math.max(1,Math.ceil(rows.length/pageSize)));
  $effect(()=>{if(page>=pages) page=pages-1;});
  const missing = $derived(members?.filter(m => !byKey.has(memberKey(m))) ?? []);
  function toggle(item: CoverageItem) { const m = memberOf(item); selected = selected.some(v => memberKey(v) === memberKey(m)) ? selected.filter(v => memberKey(v) !== memberKey(m)) : [...selected, m]; }
  function open(item: CoverageItem) { path = [...path, item]; area = query = ''; }
</script>
<section class="atlas" aria-label="Geographic catalogue">
  <header><div class="eyebrow">YOUR OFFLINE ATLAS</div><h2>Choose a place. Take it with you.</h2><p>Explore maps, terrain and regional packs. Review only what remains to download before adding to your queue.</p></header>
  <nav aria-label="Coverage navigation"><button onclick={()=>{path=[];area=query='';}}>All places</button>{#each path as place,i}<span aria-hidden="true">/</span><button aria-current={i===path.length-1?'page':undefined} onclick={()=>{path=path.slice(0,i+1);area=query='';}}>{title(place.release)}</button>{/each}</nav>
  <div class="controls"><input aria-label="Find a place" type="search" placeholder="Find a place or pack" bind:value={query}/><select aria-label="Geography" bind:value={area}><option value="">All geographies</option>{#each areas as value}<option>{value}</option>{/each}</select></div>
  <div class="layers" role="group" aria-label="Map layers">{#each [['both','Maps + terrain'],['map','Maps only'],['terrain','Terrain only']] as [value,label]}<button aria-pressed={layer===value} onclick={()=>layer=value}>{label}</button>{/each}</div>
  {#if current}<div class="pack"><div><strong>{title(current.release)}</strong><small>{members?.length ?? 0} direct members · references, not duplicate archives</small></div><Button onclick={()=>review([memberOf(current)],layer)}>Review this pack</Button></div>{/if}
  {#if selected.length}<div class="selection" role="status"><strong>{selected.length} selected</strong><Button onclick={()=>review(selected,layer)}>Review selection</Button><Button onclick={()=>selected=[]}>Clear selection</Button></div>{/if}
  <div class="legend"><span class="dot installed"></span> Installed <span class="dot"></span> Available <span class="dot partial"></span> Partial download</div>
  <div class="places">
    {#each rows.slice(page*pageSize,(page+1)*pageSize) as item (memberKey(memberOf(item)))}
      {const state = $derived(statusOf(item))}
      {const summary = $derived(summaryOf(item))}
      <article class={{installed:state==='Installed',partial:state==='Partial' || state==='Incomplete'}}>
        <div class="place-title"><label><input type="checkbox" aria-label={`Include ${title(item.release)}`} checked={selected.some(m=>memberKey(m)===memberKey(memberOf(item)))} onchange={()=>toggle(item)}/><strong>{title(item.release)}</strong></label><span class="state">{state}</span></div>
        <p>{summary?.geography?.join(' · ') || (summary?.kind==='pack'?'Regional collection':'Geography not supplied')}</p>
        <div class="facts"><span>{summary?.kind==='pack'?`${summary.members?.length??summary.count??0} members`:size(item.release.bytes)}</span><span>{summary?.kind==='pack'?'Pack':summary?.capabilities?.includes('map.elevation')?'Terrain':summary?.capabilities?.includes('map.render')?'Map':summary?.kind??'Collection'}</span><span>{summary?.provenance?.revision?.modified??'Source date unknown'}</span></div>
        {#each summary?.maps??[] as map}
          {const bounds = $derived(map.bounds_e7.map(n=>n/1e7))}
          <svg viewBox="-180 -90 360 180" role="img" aria-label={`${title(item.release)} archive bounds — ${state}`}><path d="M-180 0H180M0 -90V90"/><rect x={bounds[0]} y={-bounds[3]} width={(bounds[2]<bounds[0]?180:bounds[2])-bounds[0]} height={bounds[3]-bounds[1]}/>{#if bounds[2]<bounds[0]}<rect x="-180" y={-bounds[3]} width={bounds[2]+180} height={bounds[3]-bounds[1]}/>{/if}</svg><small>Zoom {map.min_zoom}–{map.max_zoom} · bounds {map.bounds_e7.map(n=>n/1e7).join(', ')}</small>{/each}
        <small>{summary?.provenance?.licenses?.map(l=>l.name??l.identifier).join(' · ') || 'Rights unknown — no reuse assumed'}</small>
        <div class="actions">{#if summary?.kind==='pack'}<Button disabled={path.some(p=>memberKey(memberOf(p))===memberKey(memberOf(item)))} onclick={()=>open(item)}>Explore pack</Button>{/if}<Button onclick={()=>review([memberOf(item)],layer)}>Review {summary?.kind==='pack'?'pack':'download'}</Button></div>
      </article>
    {:else}<p class="empty">No published coverage matches this selection. Try another geography or layer.</p>{/each}
    {#if missing.length}<div role="status" class="missing"><strong>Incomplete pack sources</strong><p>{missing.length} members are not in the trusted catalogue. Curation does not grant publisher trust. Add their source before installing.</p>{#each missing as m}<small>{m.id} · {m.publisher}</small>{/each}<Button onclick={()=>review(current?[memberOf(current)]:[],layer)}>Check installation plan</Button></div>{/if}
  </div>
  <div class="pagination"><Button disabled={page===0} onclick={()=>page--}>Previous places</Button><small role="status">{rows.length} places · page {page+1} of {pages}</small><Button disabled={page+1>=pages} onclick={()=>page++}>Next places</Button></div>
  <footer>Bounds indicate archive extents, not verified polygon coverage. A partial download is not offline coverage. Terrain alone does not provide a basemap.</footer>
</section>
<style>
  svg{display:block;width:100%;height:70px;background:var(--hover);margin:.65rem 0}svg path{stroke:var(--line);fill:none}svg rect{fill:var(--muted)}.installed svg rect{fill:var(--accent)}.partial svg rect{fill:#b58a45}.pagination{display:flex;align-items:center;justify-content:space-between;gap:.5rem;flex-wrap:wrap}
  .atlas{overflow:auto;overscroll-behavior:contain;scrollbar-width:thin;display:flex;flex-direction:column;gap:.8rem;min-height:0;flex:1}.atlas>*{flex-shrink:0}.eyebrow{font-size:.65rem;letter-spacing:.16em;color:var(--accent);font-weight:700}h2{font-size:clamp(1.25rem,3vw,1.8rem);letter-spacing:-.04em;margin:.35rem 0}p{color:var(--muted);font-size:.85rem;line-height:1.5;margin:.3rem 0}nav,.controls,.layers,.legend,.actions,.selection,.pack,.facts{display:flex;align-items:center;gap:.6rem;flex-wrap:wrap}nav{font-size:.8rem}button,select,input{font:inherit;color:inherit}button{cursor:pointer}nav button{border:0;background:none;color:var(--accent);padding:.4rem 0;min-height:44px}nav button[aria-current]{color:var(--muted)}.controls input,.controls select{background:var(--hover);border:1px solid var(--line);border-radius:.6rem;min-width:0;padding:.65rem;flex:1}.layers{gap:.25rem}.layers button{border:1px solid var(--line);border-radius:2rem;padding:.65rem .85rem;background:none;font-size:.8rem;min-height:44px}.layers button[aria-pressed=true]{background:var(--accent);color:var(--bg,#fff)}.legend{font-size:.7rem;color:var(--muted);gap:.4rem}.dot{width:.45rem;height:.45rem;background:var(--line);border-radius:50%;margin-left:.4rem}.dot.installed{background:var(--accent)}.dot.partial{background:#b58a45}.places{min-height:0;flex:none;display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,18rem),1fr));gap:.7rem;align-content:start;padding:.15rem .15rem .8rem}article{border:1px solid var(--line);border-radius:.85rem;padding:1rem;transition:border-color .2s,background .2s}article.installed{border-left:3px solid var(--accent)}article.partial{border-left:3px solid #b58a45}.place-title{display:flex;align-items:center;justify-content:space-between;gap:.5rem}.place-title label{display:flex;align-items:center;gap:.6rem;min-height:32px}.place-title input{accent-color:var(--accent);width:1.1rem;height:1.1rem}.state{font-size:.65rem;border:1px solid var(--line);border-radius:1rem;padding:.2rem .45rem;white-space:nowrap}.facts,small{font-size:.7rem;color:var(--muted)}small{display:block;line-height:1.6;overflow-wrap:anywhere}.facts{margin:.65rem 0}.actions{margin-top:.65rem}.pack,.selection{justify-content:space-between;background:var(--hover);padding:.8rem;border-radius:.7rem}.missing{padding:1rem;border:1px solid var(--line);border-radius:.7rem}footer{font-size:.65rem;color:var(--muted);line-height:1.5}.empty{padding:1rem}@media(prefers-reduced-motion:reduce){article{transition:none}}
</style>
