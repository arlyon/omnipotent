<script module lang="ts">
  export { default as Overview } from './Overview.svelte';
  export { preload } from './chat-model.ts';
</script>

<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import Button from './ui/Button.svelte';
  import Answer from './Answer.svelte';
  import { runTurn, type Turn } from './agent-loop.ts';
  import { generate } from './chat-model.ts';
  import { discover, passage, prompt, type Source, type Overview as Summary } from './research.ts';
  import type { ArticleView } from './reader.ts';
  import { parseArticlePath } from './routes.ts';
  import { navigation } from '../../shared/device.ts';
  const { location } = navigation();

  let { open = $bindable(), embed, navigate, article }: {
    open: boolean; embed: (text: string) => Promise<number[]>; navigate: (event: MouseEvent) => void; article?: ArticleView;
  } = $props();
  type Entry = Turn & { sources?: Source[] };
  let input: HTMLTextAreaElement;
  let thread: HTMLDivElement;
  let panel: HTMLElement;
  let history = $state<Entry[]>([]);
  let sources = $state<Source[]>([]);
  let context = $state('');
  let question = $state('');
  let draft = $state('');
  let error = $state('');
  let retryArticle: ArticleView | undefined;
  let status = $state('');
  let job = $state<AbortController>();
  let width = $state(380);
  const mobile = matchMedia('(max-width: 58rem)');
  onDestroy(() => job?.abort());
  $effect(() => {
    if (!open) return;
    const root = document.getElementById('app')!;
    const resize = () => {
      for (const child of root.children) if (child instanceof HTMLElement && child !== panel) child.inert = mobile.matches;
    };
    resize();
    mobile.addEventListener('change', resize);
    panel.focus({ preventScroll: true });
    if (!input.disabled) input.focus({ preventScroll: true });
    return () => {
      mobile.removeEventListener('change', resize);
      for (const child of root.children) if (child instanceof HTMLElement && child !== panel) child.inert = false;
    };
  });
  $effect(() => {
    document.documentElement.style.setProperty('--chat-width', `${width}px`);
    return () => document.documentElement.style.removeProperty('--chat-width');
  });
  function resize(value: number) { width = Math.max(320, Math.min(value, 600, innerWidth * .45)); }
  function close() {
    open = false;
    void tick().then(() => document.getElementById('chat-toggle')?.focus({ preventScroll: true }));
  }
  function visit(event: MouseEvent) {
    navigate(event);
    if (event.defaultPrevented && mobile.matches) open = false;
  }
  async function scroll() {
    await tick();
    if (thread) thread.scrollTop = thread.scrollHeight;
  }
  function reset() {
    job?.abort();
    job = undefined;
    history = [];
    sources = [];
    context = question = draft = error = status = '';
    void tick().then(() => input.focus());
  }
  export function follow(summary: Summary) {
    reset();
    sources = [...summary.sources];
    context = summary.text;
    history = [{ role: 'user', content: summary.question }, { role: 'assistant', content: summary.answer, sources: [...sources] }];
    open = true;
    void scroll();
  }
  export function summarize() {
    if (!article) return;
    open = true;
    if (job) { job.abort(); job = undefined; history.pop(); }
    void send(`Summarize the opening excerpt of “${article.title}” in three short sentences.`, article);
  }
  async function send(text: string, reading?: ArticleView) {
    const query = text.trim();
    if (!query || job) return;
    const controller = new AbortController();
    const { signal } = controller;
    job = controller;
    error = question = draft = '';
    retryArticle = undefined;
    const prior = reading ? [] : history.slice(-4).map(({role, content}) => ({role, content}));
    const refs = reading ? [] : [...sources];
    history.push({ role: 'user', content: query });
    void scroll();
    function report(message: string) { if (!signal.aborted) status = message; }
    try {
      let evidence = context;
      if (reading) {
        evidence = passage(reading);
        const route = parseArticlePath(location.pathname);
        if (route) refs.push({ route, title: reading.title });
      }
      const tools = reading ? [] : await discover(refs, embed, report, signal);
      if (!evidence && !prior.length) {
        const search = tools.find(t => t.name === 'search_library');
        if (search) evidence = await search.execute({query: query.slice(0, 240)}, signal);
      }
      const answer = await runTurn(prior, query, async (messages, abort) => {
        draft = '';
        return generate(prompt(messages, tools, evidence), abort, report, text => {
          if (signal.aborted) return;
          const atEnd = thread.scrollHeight - thread.clientHeight - thread.scrollTop < 60;
          draft = text;
          if (atEnd && open) void scroll();
        });
      }, tools, signal);
      signal.throwIfAborted();
      context = evidence;
      sources = refs;
      history.push({ role: 'assistant', content: answer, sources: [...refs] });
    } catch (cause) {
      if (job !== controller) return;
      history.pop();
      question = query;
      retryArticle = reading;
      error = signal.aborted ? 'Stopped.' : cause instanceof Error ? cause.message : 'Could not finish this answer.';
    } finally {
      if (job === controller) {
        job = undefined;
        status = draft = '';
        const focus = panel.contains(document.activeElement);
        await tick();
        if (open && focus) input?.focus({ preventScroll: true });
      }
    }
  }
</script>

<svelte:window onkeydown={event => { if (open && event.key === 'Escape' && !event.defaultPrevented) close(); }} />
<aside id="chat-panel" bind:this={panel} aria-label="Chat" tabindex="-1" hidden={!open}>
  <button class="resize" aria-label="Resize chat sidebar" onpointerdown={e => e.currentTarget.setPointerCapture(e.pointerId)}
    onpointermove={e => { if (e.currentTarget.hasPointerCapture(e.pointerId)) resize(innerWidth - e.clientX); }}
    onkeydown={e => { if (['ArrowLeft','ArrowRight'].includes(e.key)) { e.preventDefault(); resize(width + (e.key === 'ArrowLeft' ? 24 : -24)); } }}></button>
  <header><h2><span aria-hidden="true">✦</span> Chat</h2>
    <button onclick={reset}>+ New thread</button><button aria-label="Close chat" onclick={close}>×</button>
  </header>
  <div class="thread" bind:this={thread}>
    {#if article}<div class="reading"><small>Open article</small><strong>{article.title}</strong>
      <button onclick={summarize} disabled={!!job}>Summarize excerpt →</button></div>{/if}
    {#if !history.length}
      <h3>Ask your library</h3>
      <p>Search your collections or continue from an AI Overview. Your questions stay in this browser.</p>
    {/if}
    {#each history as turn}
      {#if turn.role === 'user'}<p class="question">{turn.content}</p>
      {:else}<Answer text={turn.content} sources={turn.sources ?? []} navigate={visit} />{/if}
    {/each}
    {#if draft}<p class="draft">{draft}</p>{/if}
  </div>
  <footer>
    {#if status}<small role="status">{status}</small>{/if}
    {#if error}<p role="alert">{error} <button onclick={() => send(question, retryArticle)} disabled={!question.trim()}>Retry</button></p>{/if}
    <form onsubmit={event => {event.preventDefault(); void send(question);}}>
      <textarea aria-label="Message" bind:this={input} bind:value={question} disabled={!!job} rows="2" maxlength="800" placeholder={history.length ? 'Ask a follow-up…' : 'Ask a question…'} onkeydown={event => {
        if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) { event.preventDefault(); void send(question); }
      }}></textarea>
      {#if job}<Button onclick={() => job?.abort()}>Stop</Button>
      {:else}<Button type="submit" class="primary" disabled={!question.trim()}>Send</Button>{/if}
    </form>
    <small>Generated locally · Check answers against sources</small>
  </footer>
</aside>

<style>
  aside:not([hidden]) { position: fixed; inset: 0 0 0 auto; width: min(var(--chat-width),45vw); display: flex; flex-direction: column; background: var(--paper); border-left: 1px solid var(--line); z-index: 10; outline: none; }
  @media (min-width: 58.01rem) {
    :global(body:has(#chat-panel:not([hidden]))) { padding-right: min(var(--chat-width),45vw); }
    :global(body:has(#chat-panel:not([hidden])) .reader) { grid-template-columns: minmax(0,1fr); padding-left: 1.5rem; width: auto; }
    :global(body:has(#chat-panel:not([hidden])) .reader nav) { left: 0; width: 2.5rem; }
    :global(body:has(#chat-panel:not([hidden])) .reader nav:not(:hover):not(:focus-within) span) { visibility: hidden; }
  }
  @media (max-width: 58rem) {
    aside:not([hidden]) { width: 100%; border: none; }
    :global(body:has(#chat-panel:not([hidden]))) { overflow: hidden; }
    .resize { display: none; }
  }
  @media (prefers-reduced-motion: no-preference) { aside:not([hidden]) { animation: reveal .18s ease-out; } }
  @keyframes reveal { from { opacity: .4; transform: translateX(1rem); } }
  header, form { display: flex; gap: .5rem; align-items: center; }
  header { border-bottom: 1px solid var(--line); padding: .65rem 1rem; }
  h2 { margin: 0 auto 0 0; font-size: 1.2rem; }
  span, .reading button { color: var(--accent); }
  h3 { margin: 1.4rem 0 .4rem; font-size: 1.4rem; }
  p { margin: .4rem 0 1rem; white-space: pre-wrap; }
  button { background: none; color: inherit; border: none; cursor: pointer; min-height: 44px; font: inherit; font-size: .9rem; }
  button:hover { color: var(--accent); }
  header button:last-child { width: 44px; font-size: 1.55rem; }
  .resize { position: absolute; left: -5px; top: 0; height: 100%; width: 10px; padding: 0; cursor: col-resize; touch-action: none; }
  .resize:hover, .resize:focus-visible { background: color-mix(in oklch,var(--accent) 15%,transparent); }
  .thread { flex: 1; overflow: auto; overscroll-behavior: contain; padding: 1.3rem; overflow-wrap: anywhere; }
  .reading { border-bottom: 1px solid var(--line); padding-bottom: .6rem; }
  .reading button { padding: 0; }
  .question { margin: 1.2rem 0 1rem auto; max-width: 85%; width: fit-content; padding: .6rem .9rem; border-radius: .85rem .85rem .2rem .85rem; background: color-mix(in oklch,var(--muted) 10%,var(--paper)); }
  footer { padding: .8rem 1.1rem max(.8rem,env(safe-area-inset-bottom)); }
  small { display: block; color: var(--muted); font-size: .8rem; }
  footer small { text-align: center; margin-block: .55rem; }
  form { border: 1px solid var(--line); padding: .55rem; border-radius: .9rem; }
  form:focus-within { border-color: var(--accent); }
  form:focus-within textarea:focus-visible { outline: none; }
  textarea { flex: 1; min-width: 0; font: inherit; background: transparent; color: inherit; border: none; resize: vertical; padding: .35rem; max-height: 25dvh; }
</style>
