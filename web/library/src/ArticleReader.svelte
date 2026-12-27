<script lang="ts">
  import type { ArticleView, Block, Formatted } from './reader.ts';
  import Table from './ui/Table.svelte';
  import { preferences } from './preferences.svelte.ts';
  import { connection } from './offline.svelte.ts';
  const showImages = $derived(preferences.images && !preferences.offline && !connection.unavailable);
  import Button from './ui/Button.svelte';
  let { article, navigate, summarize }: { article: ArticleView; navigate: (event: MouseEvent) => void; summarize?: () => void } = $props();
  import Contents from './Contents.svelte';
  import Gallery from './Gallery.svelte';
</script>

{#snippet marked(piece: Formatted['pieces'][number], depth: number)}
  {#if depth < piece.marks.length}
    <svelte:element this={piece.marks[depth]}>{@render marked(piece, depth + 1)}</svelte:element>
  {:else}{piece.value}{/if}
{/snippet}

{#snippet inline(text: Formatted)}
  {#each text.pieces as piece}
    {#if piece.href}
      {const external = $derived(piece.href.startsWith('http'))}
      <a href={piece.href} rel="noreferrer" onclick={piece.href.startsWith('/') ? navigate : undefined} title={external ? 'External link' : undefined}>{@render marked(piece, 0)}{#if external}<span class="external" aria-label="External link">↗</span>{/if}</a>
    {:else}{@render marked(piece, 0)}{/if}
  {/each}
  {#each text.related.filter((link) => link.citation) as citation}
    <sup><a href={citation.href} aria-label={`Reference ${citation.label}`}>[{citation.label}]</a></sup>
  {/each}
{/snippet}

{#snippet blocks(parts: Block[], depth: number)}
  {#each parts as part}
    {#if part.kind === 'paragraph'}
      <p>{@render inline(part.text)}</p>
    {:else if part.kind === 'list'}
      <svelte:element this={part.ordered ? 'ol' : 'ul'} start={part.ordered ? part.start : undefined}>
        {#each part.items as item}
          <li>{#if item.label}{@render inline(item.label)}{/if}{@render blocks(item.children, depth)}</li>
        {/each}
      </svelte:element>
    {:else if part.kind === 'gallery'}
      {#if showImages}<Gallery images={part.images} />{/if}
    {:else if part.kind === 'image'}
      {#key part.src}
        <figure>
          {#if showImages}<img src={part.src} alt={part.caption} width={part.width} height={part.height} loading="lazy" decoding="async" referrerpolicy="no-referrer" onerror={(event) => event.currentTarget.setAttribute('hidden', '')} />{/if}
          {#if part.caption}<figcaption>{part.caption}</figcaption>{/if}
        </figure>
      {/key}
    {:else if part.kind === 'table'}
      {const table = $derived(article.tables.get(part.id))}
      {#if table}<Table>
            {#if table.caption}<caption>{@render inline(table.caption)}</caption>{/if}
            {#if table.headers.length}<thead>{#each table.headers as row}<tr>{#each row as cell}<th rowspan={cell.rows} colspan={cell.columns}>{@render inline(cell.text)}</th>{/each}</tr>{/each}</thead>{/if}
            <tbody>{#each table.rows as row}<tr>{#each row as cell}<td rowspan={cell.rows} colspan={cell.columns}>{@render inline(cell.text)}</td>{/each}</tr>{/each}</tbody>
      </Table>{/if}
    {:else if part.kind === 'field' && part.heading?.pieces.length}
      <dl id={part.id >= 0 ? `node-${part.id}` : undefined}>
        <dt>{@render inline(part.heading)}</dt>
        <dd>{@render blocks(part.children, depth)}</dd>
      </dl>
    {:else}
      <section id={part.id >= 0 ? `node-${part.id}` : undefined}>
        {#if part.heading?.pieces.length}
          <svelte:element this={depth > 4 ? 'h5' : `h${depth}`}>{@render inline(part.heading)}</svelte:element>
        {/if}
        {@render blocks(part.children, depth + 1)}
      </section>
    {/if}
  {/each}
{/snippet}

<div class="reader">
  <Contents />
  <article class="reading" aria-labelledby="article-title">
    <header class="article-head">
      <h1 id="article-title" tabindex="-1">{article.title}</h1>
      {#if summarize}<Button onclick={summarize} title="Summarize the opening excerpt"><span aria-hidden="true">✦</span> Summarize</Button>{/if}
      {#if article.source}<a href={article.source} rel="noreferrer" class="origin">Original article</a>{/if}
      {#if article.facts.length}<a class="jump" href="#facts">Quick facts</a>{/if}
    </header>
    {#if article.lead && !article.hasAbstract}<p>{@render inline(article.lead)}</p>{/if}
    {@render blocks(article.parts, 2)}
    {@render blocks(article.seeAlso, 2)}
    {#if article.references.length}
      <section aria-labelledby="reference-heading"><h2 id="reference-heading">References</h2>
        <ol>{#each article.references as reference, i}<li id={`reference-${i + 1}`}>{@render inline(reference)}</li>{/each}</ol>
      </section>
    {/if}
  </article>
  {#if article.facts.length}
    <aside class="facts" id="facts"><h2>Quick facts</h2>{@render blocks(article.facts, 3)}</aside>
  {/if}
</div>

<style>
  .reader { display: grid; grid-template-columns: minmax(0, 1fr) minmax(18rem, 31%); align-items: start; gap: clamp(2rem, 5vw, 4rem); }
  .reader:not(:has(aside)) { grid-template-columns: minmax(0, 42rem); justify-content: center; }
  @media (max-width: 60rem) { .reader { padding-left: 1.75rem; } }
  @media (min-width: 88rem) { .reader:has(aside) { width: 72rem; padding-left: 10.5rem; } }
  .reading { min-width: 0; font-size: 1.08rem; line-height: 1.72; overflow-wrap: anywhere; }
  .reading > p:first-of-type { font-size: 1.18rem; }
  @media (prefers-reduced-motion: no-preference) {
    .reading > p:first-of-type { view-transition-name: article-lead; }
    :global(::view-transition-new(article-lead)) {
      animation: reveal-lead 220ms cubic-bezier(.18,.86,.24,1) 60ms both;
    }
  }
  @keyframes reveal-lead {
    from { opacity: 0; transform: translateY(10px); }
    to { opacity: 1; transform: translateY(0); }
  }
  .reader a { color: oklch(40% .12 30); text-decoration-color: oklch(75% .07 30); text-decoration-thickness: 1px; }
  .reader a:hover { color: var(--accent); text-decoration-color: currentColor; }
  .jump { display: none; }
  aside { min-width: 0; overflow-wrap: anywhere; font-size: .91rem; }
  .facts h2 { margin: .4rem 0 1rem; font-size: 1.18rem; }
  .facts :is(h3,h4,h5) { margin: 1.45rem 0 .55rem; font: 600 .94rem/1.35 Allo, sans-serif; letter-spacing: -.01em; }
  .facts p { margin: 0; }
  dl { display: grid; grid-template-columns: 38% 1fr; gap: .9rem; border-top: 1px solid var(--line); margin: 0; padding-block: .65rem; line-height: 1.45; }
  dt { color: var(--muted); font-size: .875rem; }
  dd { margin: 0; min-width: 0; font-variant-numeric: tabular-nums; }
  dd :is(ul,ol) { margin-block: 0; }
  .facts a:not(:hover) { color: inherit; text-decoration-color: var(--line); }
  .facts figure { text-align: center; }
  figure { margin: 1rem 0; }
  img { max-width: 100%; height: auto; border-radius: .4rem; }
  figcaption { font-size: .9rem; color: var(--muted); }
  ul, ol { padding-inline-start: 1.45em; }
  li ul, li ol { margin-block: .3em; }
  li:target { background: oklch(94% .048 70); }
  section[aria-labelledby=reference-heading] { font-size: .94rem; }
  .article-head :global(button) { margin: .75rem 1rem 0 0; color: var(--accent); }
  .article-head { padding-bottom: 1.4rem; border-bottom: 1px solid var(--line); margin-bottom: 1.75rem; }
  h1, h2, h3, h4, h5 { line-height: 1.13; letter-spacing: -.025em; text-wrap: balance; }
  h1 { margin: 0; font-size: 2.65rem; font-weight: 600; letter-spacing: -.045em; view-transition-name: article-title; }
  h1:focus { outline: none; }
  h2 { margin: 1.6em 0 .5em; font-size: 1.65rem; }
  h3, h4, h5 { margin: 1.3em 0 .25em; }
  p { margin: .85em 0; }
  li { padding-bottom: .2em; }
  li p { margin: 0; }
  section[id], li[id] { scroll-margin-top: 1.4rem; }
  .origin { display: inline-block; margin: .75rem 0 0; font-size: .9rem; }
  sup { font-size: .72rem; vertical-align: super; }
  @media (max-width: 52rem) {
    .jump { display: inline-block; margin-left: 1rem; font-size: .9rem; }
    .reader { row-gap: .65rem; }
  }
  .external { font-size: .72em; line-height: 0; vertical-align: super; }
  @media (max-width: 52rem) { .reader { grid-template-columns: minmax(0, 1fr); } h1 { font-size: 2rem; } }
</style>
