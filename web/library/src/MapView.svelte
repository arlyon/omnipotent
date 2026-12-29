<script lang="ts">
  import { onMount } from 'svelte';
  import { navigation, deviceFetch } from '../../shared/device.ts';
  const {location, history} = navigation();
  import { addProtocol, removeProtocol, Map as Atlas, Marker, GeolocateControl, NavigationControl, ScaleControl, LngLat, setWorkerUrl, type GeoJSONFeature } from 'maplibre-gl';
  import worker from 'maplibre-gl/dist/maplibre-gl-worker.mjs?url';
  import 'maplibre-gl/dist/maplibre-gl.css';
  import { landmarkIcon, mapStyle, type Archive } from './map-style.ts';
  import { contains, coordinates, geoUri, normalize, type Position } from './geo.ts';
  import { covered, coverageBounds, coverageCenter, longitude, ranked, resolveTile, terrainImage, vectorTiers } from './map-tiles.ts';
  import Button from './ui/Button.svelte';
  import SettingsPage from './ui/SettingsPage.svelte';

  let { archives, terrain, searchLibrary }: { archives: Archive[]; terrain: Archive[]; searchLibrary: (name: string) => void } = $props();
  type Place = { title: string; kind: string; point: Position; aliases: string; distance: number; rank: number };
  let canvas: HTMLDivElement;
  let input: HTMLInputElement;
  let map: Atlas | undefined;
  let marker: Marker | undefined;
  let archive = $state<Archive>();
  let coverage = $state('');
  let visibleSources = $state<Archive[]>([]);
  let showCredits = $state(false);
  const credits = $derived([...new Map(visibleSources.flatMap(a => a.licenses.map(l => [JSON.stringify(l), l] as const))).values()]);
  const creditLine = $derived([...new Set(credits.map(l => l.attribution?.split('. ')[0] || l.name || l.identifier))].join(' · '));
  const installed = () => [...archives,...terrain];
  const motion = () => window.matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : 1;
  let selected = $state<Place>();
  let copyStatus = $state('');
  async function copyPin(item: Place) {
    try {
      await navigator.clipboard.writeText(geoUri(item.point));
      if (selected === item) copyStatus = 'Copied. Paste into Search to reopen.';
    } catch {
      if (selected === item) copyStatus = `Copy manually: ${geoUri(item.point)}`;
    }
  }
  let query = $state('');
  let focused = $state(false);
  let results = $state<Place[]>([]);
  let loading = $state(true);
  let drawing = $state(true);
  let error = $state('');
  let tilted = $state(false);
  let moved = $state(false);
  let timer: ReturnType<typeof setTimeout>;
  let candidates: Place[] | undefined;
  const label = (a:Archive) => a.title || a.id;
  const position = ([lon,lat]: Position) => `${lat.toFixed(5)}, ${lon.toFixed(5)}`;
  const pin = (point: Position): Place => ({title:'Dropped pin',kind:'Coordinates',point,aliases:'',distance:0,rank:0});
  const distance = (meters:number) => meters < 1000 ? `${Math.round(meters)} m` : `${(meters/1000).toFixed(1)} km`;
  const params = new URLSearchParams(location.search);

  function place(feature: GeoJSONFeature): Place | undefined {
    const p = feature.properties;
    const title = p['name:en'] || p.name;
    if (typeof title !== 'string' || !title) return;
    const g = feature.geometry;
    const line = g.type === 'LineString' ? g.coordinates : g.type === 'MultiLineString' ? g.coordinates[0] : undefined;
    const xy = g.type === 'Point' ? g.coordinates : line?.[Math.floor(line.length/2)];
    if (!xy) return;
    const point: Position = [longitude(xy[0]),xy[1]];
    const kind = String(p.kind || p['pmap:kind'] || 'place').replaceAll('_',' ');
    const rank = Number(p.min_zoom ?? p['pmap:min_zoom'] ?? 17);
    return { title, point, kind, aliases: normalize(`${title} ${p.name || ''} ${kind}`),
      distance: map?.getCenter().distanceTo(new LngLat(...point)) ?? 0,
      rank: Number.isFinite(rank) ? rank : 17 };
  }
  function lookUp() {
    if (!focused || !map) return;
    const at = coordinates(query);
    if (at) { results = [pin(at)]; return; }
    if (!map.isStyleLoaded()) { results = []; return; }
    const term = normalize(query);
    if (!candidates) {
      const unique = new Map<string,Place>();
      const bounds = map.getBounds();
      for (const sourceLayer of ['places','pois','roads']) {
        for (const feature of vectorTiers(archives).flatMap(tier => map!.querySourceFeatures(tier.id, {sourceLayer}))) {
          const item = place(feature);
          if (!item) continue;
          const visiblePoint: Position = [item.point[0] + 360*Math.round((map.getCenter().lng-item.point[0])/360),item.point[1]];
          if (!bounds.contains(visiblePoint)) continue;
          const key = `${item.title}:${item.kind}`;
          if (item.distance < (unique.get(key)?.distance ?? Infinity)) unique.set(key,item);
        }
      }
      candidates = [...unique.values()].sort((a,b) => a.distance-b.distance);
    }
    const matches = candidates.filter(item => item.aliases.includes(term));
    // Prefer exact names and prominent landmarks to businesses on the same street.
    if (term) {
      const priority = (item: Place) => normalize(item.title) === term ? 0 : item.aliases.startsWith(term) ? 1 : 2;
      matches.sort((a,b) => priority(a)-priority(b) || a.rank-b.rank || a.title.length-b.title.length || a.distance-b.distance);
    }
    results = matches.slice(0,6);
  }
  function dismiss() {
    focused = false;
    input?.blur();
  }
  function clear() {
    selected = undefined; query = ''; marker?.remove();
    history.replaceState({},'',`/map?archive=${encodeURIComponent(archive?.id || '')}`);
  }
  function select(item: Place, fly = true) {
    dismiss();
    item = {...item, point:[longitude(item.point[0]),item.point[1]]};
    const source = [...ranked(archives), ...ranked(terrain)].find(a => contains(a.bounds,item.point));
    if (!source) { error = 'Outside the installed coverage. Try another location.'; return; }
    if (!map) return;
    archive = source;
    error = ''; selected = item; query = ''; copyStatus = '';
    marker?.remove();
    const element = document.createElement('div');
    element.className='map-pin';
    marker = new Marker({element,anchor:'bottom'}).setLngLat(item.point).addTo(map);
    history.replaceState({},'',`/map?archive=${encodeURIComponent(source.id)}&at=${geoUri(item.point).slice(4)}`);
    if (fly) map.flyTo({center:item.point, zoom:Math.max(map.getZoom(),Math.min(16,source.max_zoom+1)), duration:700*motion(), offset:offset()});
  }
  function offset(): Position { return canvas.clientWidth > 800 ? [80,0] : [0,-45]; }
  function fit() {
    if (!map || !archive) return;
    map.fitBounds(coverageBounds(archive),{padding:28,duration:600*motion(),bearing:map.getBearing(),pitch:map.getPitch()});
  }
  function open(source: Archive) {
    archive=source;
    if (map) { fit(); return; }
    candidates=undefined; error=''; loading=true;
    const [w,s,e,n] = source.bounds;
    const regional = e-w > 1 || n-s > 1;
    try {
      const instance = new Atlas({ container:canvas, style:mapStyle(archives,terrain),
        center:coverageCenter(source),
        zoom:Math.min(regional ? 6 : 14.6,source.max_zoom), minZoom:0, maxZoom:22,
        attributionControl:false, renderWorldCopies:true, maxPitch:58, fadeDuration:220*motion() });
      map = instance;
      function updateCoverage() {
        const bounds = instance.getBounds();
        const visible = installed().filter(a => {
          const [[w,s],[e,n]] = coverageBounds(a);
          const shift = 360*Math.round((bounds.getCenter().lng-(w+e)/2)/360);
          return n >= bounds.getSouth() && s <= bounds.getNorth() && e+shift >= bounds.getWest() && w+shift <= bounds.getEast();
        });
        visibleSources = visible;
        coverage = !archives.length ? 'Terrain only installed · no streets or places' : !covered(archives,[instance.getCenter().lng,instance.getCenter().lat]) ? 'Map centre outside installed map bounds' : !covered(terrain,[instance.getCenter().lng,instance.getCenter().lat]) ? 'No installed terrain at map centre' : '';

      }
      updateCoverage();
      instance.addControl(new NavigationControl({visualizePitch:true}), 'bottom-right');
      const locate = new GeolocateControl({trackUserLocation:true,showAccuracyCircle:true});
      locate.on('outofmaxbounds',()=>error='Your location is outside this map.');
      locate.on('error',()=>error='Location unavailable. Check browser permissions.');
      instance.addControl(locate, 'bottom-right');
      instance.addControl(new ScaleControl({maxWidth:92}),'bottom-left');
      instance.on('style.load',()=>{
        if (!instance.hasImage('landmark')) instance.addImage('landmark',landmarkIcon(),{pixelRatio:2});
      });
      instance.on('load',()=>{loading=false;lookUp();});
      instance.on('pitchend',()=>{
        if (terrain.length && instance.getSource('elevation')) {
          const active = instance.getPitch() > 5;
          if (active !== !!instance.getTerrain()) instance.setTerrain(active ? {source:'elevation',exaggeration:1} : null);
        }
        for (const tier of vectorTiers(archives)) instance.setPaintProperty(`relief-${tier.max}`,'fill-extrusion-opacity',instance.getPitch() > 5 ? .93 : 0);
      });
      instance.on('error', e=>{console.warn('Local map:',e.error.message);loading=false;error='Some map data could not be displayed.';});
      instance.on('movestart',()=>{dismiss();moved=true;drawing=true;});
      instance.on('moveend',()=>{candidates=undefined; tilted=instance.getPitch()>5;updateCoverage();});
      instance.on('idle',()=>{drawing=false;candidates=undefined;lookUp();});
      instance.on('click',e=>{
        if (focused) {dismiss();return;}
        const features=instance.queryRenderedFeatures(e.point,{layers:vectorTiers(archives).flatMap(tier => ['points','landmarks','districts','streets'].map(id => `${id}-${tier.max}`))});
        const match=features.map(place).find(item=>item!==undefined);
        const point: Position = [e.lngLat.lng,e.lngLat.lat];
        const item = match && match.kind.endsWith('road') ? {...match,point} : match ?? pin(point);
        select(item,false);
        instance.easeTo({center:item.point,duration:420*motion(),offset:offset()});
      });
    } catch (cause) {
      console.warn(cause); loading=false; error='Map rendering unavailable. This view requires WebGL 2.';
    }
  }
  onMount(()=>{
    addProtocol('atlas',async ({url},controller)=>{
      const address = new URL(url);
      const parts = address.pathname.split('/').filter(Boolean).map(Number);
      const dem = address.hostname === 'terrain';
      if ((!dem && address.hostname !== 'vector') || parts.length !== (dem ? 3 : 4)) throw Error('Invalid atlas tile URL');
      const [z,x,y] = parts.slice(dem ? 0 : 1);
      const tile = {z,x,y};
      const sources = dem ? terrain : archives.filter(a => a.max_zoom === parts[0]);
      const resolved = await resolveTile(sources,tile,deviceFetch,location.origin,controller.signal,dem);
      return {data:dem ? await terrainImage(tile,resolved) : resolved?.data ?? new ArrayBuffer(0)};
    });
    setWorkerUrl(new URL(worker,window.location.href).href);
    const at = coordinates(params.get('at') ?? '');
    const source = installed().find(a=>a.id===params.get('archive')) ?? (at && installed().find(a=>contains(a.bounds,at))) ?? installed()[0];
    if (params.has('at') && !at) query = params.get('at') ?? '';
    open(source);
    if (at) select(pin(at));
    else if (params.has('at')) error='Use latitude, longitude in decimal degrees.';
    return ()=>{clearTimeout(timer);marker?.remove();map?.remove();removeProtocol('atlas');};
  });
</script>

<div class="atlas" role="region" aria-label="Offline map">
  <div class="canvas" aria-busy={drawing} bind:this={canvas}></div>
  <aside class="credits" aria-label="Map sources">
    <span>{creditLine}</span><button onclick={()=>showCredits=true}>Sources</button>
  </aside>
  {#if showCredits}
    <SettingsPage title="Map sources" close={()=>showCredits=false}>
        <p>Installed coverage intersecting this view: {visibleSources.map(label).join(', ') || 'None'}.</p>
        {#each credits as l}
          <h3>{l.name || l.identifier}</h3>
          {#if l.attribution}<p>{l.attribution}</p>{/if}
          {#if l.url?.startsWith('https://')}<a href={l.url} target="_blank" rel="noreferrer">{l.url}</a>{/if}
        {/each}
        {#each visibleSources.filter(a=>!a.licenses.length) as a}<p>{label(a)}: no licence supplied. No reuse rights assumed.</p>{/each}
    </SettingsPage>
  {/if}
  <div class="tools">
    <div class="finder" onfocusout={e=>{if (!e.currentTarget.contains(e.relatedTarget as Node | null)) focused=false;}}>
      <form onsubmit={event=>{event.preventDefault();lookUp();if(results[0])select(results[0]);}}>
        <svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="10.5" cy="10.5" r="6.8"/><path d="m16 16 5 5"/></svg>
        <input bind:this={input} type="search" placeholder="Search this area or enter coordinates" aria-label="Search this area or enter coordinates" autocomplete="off" bind:value={query}
          onfocus={()=>{focused=true;lookUp();}} onkeydown={e=>{if(e.key==='Escape')dismiss();}}
          oninput={()=>{clearTimeout(timer);timer=setTimeout(lookUp,90);}} />
      </form>
      {#if focused}
        <div class="matches">
          <small>{query ? 'In this area' : 'Near the map centre'}</small>
          {#each results as item}
            <button onclick={()=>select(item)}><span>{item.title}<small>{item.aliases ? item.kind : position(item.point)}</small></span>{#if item.aliases}<small>{distance(item.distance)}</small>{/if}</button>
          {:else}<p>{loading ? 'Loading places…' : 'No matches here. Pan or zoom out to search another area.'}</p>{/each}
        </div>
      {/if}
    </div>
    {#if !focused && archive}
      <div class="actions">
        {#if installed().length > 1}
          <select aria-label="Go to installed coverage" value={archive.id} onchange={e=>{const source=installed().find(a=>a.id===e.currentTarget.value);if(source)open(source);}}>
            {#each installed() as a}<option value={a.id}>{label(a)}</option>{/each}
          </select>
        {:else}<button onclick={fit} title="Fit map to coverage"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 6l6-3 6 3 6-3v15l-6 3-6-3-6 3zM9 3v15m6-12v15"/></svg>{label(archive)}</button>{/if}
        <button aria-label="Tilt map" aria-pressed={tilted} onclick={()=>map?.easeTo({pitch:tilted?0:48,duration:500*motion()})}>{tilted?'2D':'3D'}</button>
        {#if moved && installed().length > 1}<button onclick={fit}>Fit map</button>{/if}
      </div>
    {/if}
    {#if coverage && !error}<p class="message" role="status">{coverage}</p>{/if}
    {#if error}<p class="message" role="alert">{error}</p>{:else if loading}<p class="message" role="status">Drawing map…</p>{/if}
  </div>
  {#if selected && !focused}
    {const item = $derived(selected)}
    <div class="sheet" role="region" aria-label="Selected place">
      <button class="close" aria-label="Clear selection" onclick={clear}>×</button>
      <small>{item.kind}</small><h1>{item.title}</h1>
      <button class="coordinates" aria-label={`Copy coordinates ${position(item.point)}`} onclick={() => copyPin(item)}>
        {position(item.point)}
        <svg viewBox="0 0 24 24" aria-hidden="true"><rect x="8" y="8" width="12" height="13" rx="2"/><path d="M5 16H4a1 1 0 0 1-1-1V5a2 2 0 0 1 2-2h10a1 1 0 0 1 1 1v1"/></svg>
      </button>
      <small role="status">{copyStatus}</small>
      {#if item.aliases}<Button onclick={()=>searchLibrary(item.title)}>Search library</Button>{/if}
    </div>
  {/if}
</div>

<style>
  :global(#app:has(.atlas)) { max-width:none; padding:0; height:100dvh; display:flex; flex-direction:column; }
  :global(#app:has(.atlas) > header) { padding-inline:clamp(1rem,4vw,3rem); min-height:4.4rem; flex-shrink:0; }
  .atlas { position:relative; flex:1; min-height:0; isolation:isolate; background:#f2efe8; --shadow:0 2px 5px #3a322817,0 8px 24px #3a322814; }
  .canvas { position:absolute; inset:0; }
  .credits { position:absolute; right:0; bottom:0; max-width:100%; display:flex; align-items:center; padding-left:.4rem; background:#fffdf5ed; color:var(--ink); font-size:.72rem; }
  .credits span { overflow:hidden; white-space:nowrap; text-overflow:ellipsis; }
  .credits button { font:inherit; text-decoration:underline; color:inherit; border:0; background:none; cursor:pointer; padding:.4rem .55rem; }
  .canvas :global(.maplibregl-ctrl-bottom-right), .canvas :global(.maplibregl-ctrl-bottom-left) { bottom:2rem; }
  .tools,.sheet { position:absolute; left:1.25rem; width:min(24rem, calc(100% - 2.5rem)); }
  .tools { top:1.25rem; z-index:2; pointer-events:none; }
  .finder,.actions button,.actions select,.sheet,.message { background:var(--paper); color:var(--ink); border:1px solid #3932281c; border-radius:1.4rem; box-shadow:var(--shadow); pointer-events:auto; }
  .finder { overflow:hidden; }
  form,.actions,button { display:flex; align-items:center; gap:.65rem; }
  form { padding:0 1rem; }
  input,button,select { font:inherit; color:inherit; border:0; background:none; }
  input { flex:1; min-width:0; height:3.1rem; outline:none; font-size:1rem; }
  .finder:focus-within { border-color:var(--ink); }
  svg { width:1.2rem; height:1.2rem; fill:none; stroke:currentColor; stroke-width:1.7; stroke-linecap:round; stroke-linejoin:round; }
  .actions { margin-top:.6rem; gap:.5rem; flex-wrap:wrap; }
  button,select { cursor:pointer; }
  .actions button,.actions select { min-height:2.5rem; padding:0 1rem; font-size:.92rem; font-weight:600; max-width:68%; overflow:hidden; }
  .actions button:hover,.matches button:hover,.matches button:focus-visible { background:#eeeae4; }
  .matches { max-height: min(55dvh,24rem); overflow:auto; padding-bottom:.45rem; border-top:1px solid var(--line); }
  .matches > small,.matches p { padding:.8rem 1rem; display:block; margin:0; }
  .matches button { width:100%; min-height:3.4rem; text-align:left; padding:.55rem 1rem; justify-content:space-between; line-height:1.25; }
  .matches span { min-width:0; overflow-wrap:anywhere; }
  small { display:block; color:var(--muted); font-size:.83rem; }
  .matches button > small { flex:none; }
  .message { padding:.65rem 1rem; width:fit-content; font-size:.9rem; }
  .sheet { bottom:4.5rem; padding:1.1rem 1.3rem; border-radius:1rem; overflow-wrap:anywhere; }
  .sheet h1 { margin:.2rem 0; font-size:1.4rem; line-height:1.16; letter-spacing:-.035em; }
  .sheet small { text-transform:capitalize; }
  .coordinates { padding:0; min-height:44px; color:var(--muted); font-variant-numeric:tabular-nums; flex-wrap:wrap; }
  .coordinates:is(:hover,:focus-visible) { color:var(--accent); }
  .coordinates + small { text-transform:none; user-select:all; }
  .actions button[aria-pressed=true] { background:var(--ink); color:var(--paper); }
  @media (prefers-reduced-motion:no-preference) {
    .sheet { animation: arrive .22s cubic-bezier(.22,1,.36,1); }
    .canvas :global(.map-pin) { animation: plant .24s cubic-bezier(.22,1,.36,1); }
    .actions button { transition: transform .14s, background-color .14s; }
    .actions button:active { transform:translateY(2px); }
  }
  @keyframes arrive { from { opacity:0; transform:translateY(8px); } }
  @keyframes plant { from { opacity:0; translate:0 -12px; } }
  .sheet :global([data-slot=button]) { margin-top:.65rem; }
  .close { float:right; font-size:1.5rem; width:2.6rem; height:2.6rem; justify-content:center; margin:-.5rem -.65rem 0 0; }
  .canvas :global(.map-pin) { width:2rem; height:2.45rem; pointer-events:none; }
  .canvas :global(.map-pin)::before { content:''; box-sizing:border-box; position:absolute; inset:0 0 auto; height:2rem; border:3px solid white; border-radius:50% 50% 50% 0; transform:rotate(-45deg); background:var(--accent); box-shadow:-3px 4px 8px #38251c40; }
  .canvas :global(.map-pin)::after { content:''; position:absolute; top:.68rem; left:.68rem; width:.64rem; height:.64rem; border-radius:50%; background:white; }
  .canvas :global(.maplibregl-ctrl-group) { border-radius:.85rem; box-shadow:var(--shadow); background:var(--paper); overflow:hidden; }
  .canvas :global(.maplibregl-ctrl-group button) { width:42px; height:42px; }
  .canvas :global(.maplibregl-ctrl-scale) { font: .78rem Allo,sans-serif; border-color:var(--ink); }
  @media(max-width: 42rem) {
    :global(#app:has(.atlas) > header) { flex-direction:row; align-items:center; padding:.5rem .9rem; gap:.3rem; }
    :global(#app:has(.atlas) > header nav) { width:auto; gap:.55rem; }
    :global(#app:has(.atlas) > header nav a[title]) { display:none; }
    :global(#app:has(.atlas) > header .brand) { font-size:1.16rem; }
    :global(#app:has(.atlas) > header .brand svg) { width:1.3rem; margin-right:.25rem; }
    .tools,.sheet { left:.7rem; width:calc(100% - 1.4rem); }
    .tools { top:.7rem; }
    .sheet { width:calc(100% - 5rem); }
    form { padding:0 .8rem; }
  }
</style>
