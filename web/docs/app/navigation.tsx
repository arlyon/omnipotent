'use client';

import { useEffect, useRef, useState } from 'react';
import { usePathname } from 'next/navigation';
import { sections } from './chapters.mjs';

const icons = {
  overview: 'M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z',
  start: 'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM16 8l-2.5 5.5L8 16l2.5-5.5z',
  collections: 'm3 7 9-4 9 4-9 4zM3 12l9 4 9-4M3 17l9 4 9-4',
  reading: 'M12 6Q8 3 2 5v14q6-2 10 1 4-3 10-1V5q-6-2-10 1v14',
  maps: 'm3 5 6-2 6 2 6-2v16l-6 2-6-2-6 2zM9 3v16m6-14v16',
  assistants: 'M10 4q1 8 8 9-7 1-8 9-1-8-8-9 7-1 8-9ZM19 2v6m-3-3h6',
  device: 'M6 5V2m0 3h12q2 0 2 2v13q0 2-2 2H6q-2 0-2-2V7q0-2 2-2Zm2 4h8v5H8zm5 9h3',
  recovery: 'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM9 9a3 3 0 1 1 4 2.8q-1 .4-1 2M12 17h.01',
  reference: 'm7 7-5 5 5 5m10-10 5 5-5 5M14 4l-4 16',
  search: 'M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0Zm-2 5 6 6',
  menu: 'M3 6h18M3 12h18M3 18h18',
  hardware: 'M4 5h16v14H4zM8 9h4v6H8zm8 0v1m0 4v1',
  bom: 'M3 4h18v16H3zM3 9h18M3 14h18M9 4v16',
  mainboard: 'M6 6h12v12H6zM9 6V2m6 4V2M9 22v-4m6 4v-4M2 9h4m-4 6h4m12-6h4m-4 6h4M10 10h4v4h-4z',
  peripherals: 'M8 8a6 6 0 0 0 0 8M16 8a6 6 0 0 1 0 8M5 5a10 10 0 0 0 0 14M19 5a10 10 0 0 1 0 14M12 11v2',
  power: 'm14 2-11 12h8l-1 8 11-12h-8z',
  mechanics: 'M3 7l9-5 9 5v10l-9 5-9-5zM3 7l9 5 9-5M12 12v10M7.5 4.5l9 5',
  architecture: 'M9 2h6v6H9zM2 16h6v6H2zm14 0h6v6h-6zM12 8v4m-7 4v-4h14v4',
  entrypoints: 'M3 12h13m-5-5 5 5-5 5M14 3h7v18h-7',
  graph: 'M3 3h6v6H3zm12 12h6v6h-6zM9 6h9v9M6 9v9h9',
  modules: 'M3 3h8v8H3zM15 3h6v6h-6zM3 15h6v6H3zm10-2h8v8h-8z',
  packer: 'M3 4h18v5H3zM5 9v11h14V9m-9 4h4',
  packages: 'M3 7l9-5 9 5v10l-9 5-9-5zM3 7l9 5 9-5M12 12v10M7 5l9 5',
  web: 'M2 4h20v16H2zM2 9h20M6 6.5h1',
  linux: 'M3 4h18v14H3zM8 22h8M7 8l3 3-3 3m6 0h3',
  s31: 'M5 5h14v14H5zM8 2v3m8-3v3M8 19v3m8-3v3M9 9h6v6H9z',
  c6: 'M4 8h16v12H4zM8 4q4-3 8 0M8 12h4v4H8z',
  browser: 'M2 4h20v16H2zM6 9l3 6 3-5 3 5 3-6',
  application: 'M3 5h18v6H3zM3 14h18v6H3zM7 8h1m-1 9h1',
  build: 'M3 5l7 7-7 7m10 0h8',
  firmware: 'M3 4h18v16H3zM7 9l3 3-3 3m6 0h4',
  protocols: 'M3 8h18l-4-4M21 16H3l4 4',
  formats: 'M5 2h9l5 5v15H5zM14 2v6h5M9 12h6m-6 4h6',
  omnibin: 'M3 4h18v5H3zM5 9v11h14V9m-9 4h4',
  compression: 'M3 3l7 7m-6 0h6V4M21 21l-7-7m0 6v-6h6',
  geography: 'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM3 12h18M12 3q-8 9 0 18 8-9 0-18',
  embeddings: 'M4 4v16h16M8 16 19 5m-6 0h6v6',
  ranking: 'M3 5h17M3 10h13M3 15h9M3 20h5',
  bm25: 'M4 20V9m5 11V4m5 16v-7m5 7V7',
  simd: 'M3 5h18M3 12h18M3 19h18M7 3v4m6 3v4m4 3v4',
  verification: 'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM8 12l3 3 5-6',
};
export function Icon({ name }: { name: keyof typeof icons }) {
  return (
    <svg
      aria-hidden="true"
      width="19"
      height="19"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.65"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d={icons[name]} />
    </svg>
  );
}

type Chapter = { slug: string; title: string; topics: { id: string; title: string; text: string }[] };
export function Navigation({ pages }: { pages: Chapter[] }) {
  const active = usePathname().split('/').filter(Boolean).at(-1) || 'overview';
  const dialog = useRef<HTMLDialogElement>(null);
  const menu = useRef<HTMLDialogElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState('');
  function search() {
    menu.current?.close();
    setQuery('');
    dialog.current?.showModal();
    input.current?.focus();
  }
  useEffect(() => {
    const rail = document.querySelector('.rail');
    const current = rail?.querySelector('[aria-current=page]');
    if (rail && current && current.getBoundingClientRect().bottom > innerHeight) {
      rail.scrollTop += current.getBoundingClientRect().top - innerHeight / 2;
    }
  }, [active]);
  useEffect(() => {
    function shortcut(event: KeyboardEvent) {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault();
        search();
      }
    }
    document.addEventListener('keydown', shortcut);
    return () => document.removeEventListener('keydown', shortcut);
  }, []);
  const terms = query.trim().toLowerCase().split(/\s+/);
  const matches = pages
    .flatMap((page) => page.topics.map((topic) => ({ ...topic, page })))
    .filter(({ title, text, page }) =>
      terms.every((term) => `${page.title} ${title} ${text}`.toLowerCase().includes(term)),
    )
    .filter(({ id }) => query.trim() || !id)
    .sort(
      (a, b) =>
        Number(b.title.toLowerCase().includes(terms[0])) - Number(a.title.toLowerCase().includes(terms[0])),
    );
  function link(slug: string, title: string) {
    return (
      <a
        key={slug}
        href={slug === 'overview' ? '/docs/' : `/docs/${slug}/`}
        aria-current={active === slug ? 'page' : undefined}
        onClick={() => menu.current?.close()}
      >
        <Icon name={slug as keyof typeof icons} />
        {title}
      </a>
    );
  }
  const nav = (
    <nav aria-label="Manual">
      {link('overview', 'Overview')}
      {sections.map((group) => (
        <section key={group.title}>
          <h2>{group.title}</h2>
          {group.pages.map((slug) => link(slug, pages.find((p) => p.slug === slug)!.title))}
        </section>
      ))}
    </nav>
  );
  return (
    <>
      <header className="topbar">
        <div>
          <button className="mobile" aria-label="Show chapters" onClick={() => menu.current?.showModal()}>
            <Icon name="menu" />
          </button>
          <a className="wordmark" href="/">
            <svg viewBox="0 0 32 32" width="26" height="26" aria-hidden="true">
              <path d="M4 25V7h6v12h5V7h6v12h5V7h2v18H4Z" />
            </svg>
            Omnipotent
          </a>
          <a className="docs-link" href="/docs/">
            Docs
          </a>
          <button className="search" onClick={search} aria-label="Search documentation">
            <Icon name="search" />
            <span>Search documentation</span>
            <kbd>⌘ K</kbd>
          </button>
          <a href="https://github.com/arlyon/omnipotent" className="workbench">
            Source code <span aria-hidden="true">↗</span>
          </a>
        </div>
      </header>
      <aside className="rail">{nav}</aside>
      <dialog aria-label="Chapters" ref={menu} className="drawer">
        <button onClick={() => menu.current?.close()}>Close ×</button>
        {nav}
      </dialog>
      <dialog
        aria-label="Search documentation"
        ref={dialog}
        className="finder"
        onClick={(event) => {
          if (event.target === dialog.current) dialog.current.close();
        }}
      >
        <div className="query">
          <Icon name="search" />
          <input
            type="search"
            aria-label="Search the manual"
            ref={input}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search the manual…"
            onKeyDown={(e) => {
              if (e.key === 'Enter') dialog.current?.querySelector('a')?.click();
              if (e.key === 'ArrowDown') {
                e.preventDefault();
                dialog.current?.querySelector('a')?.focus();
              }
            }}
          />
          <button onClick={() => dialog.current?.close()}>Close</button>
        </div>
        <div
          className="matches"
          onKeyDown={(e) => {
            const item = e.target;
            if (!(item instanceof HTMLAnchorElement)) return;
            if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
              e.preventDefault();
              const next =
                e.key === 'ArrowDown'
                  ? item.nextElementSibling
                  : (item.previousElementSibling ?? input.current);
              if (next instanceof HTMLElement) next.focus();
            }
          }}
        >
          {!matches.length && <p role="status">No matching sections. Try “map”, “storage” or “model”.</p>}
          {matches.map(({ page, title, id }) => (
            <a
              key={`${page.slug}/${id}`}
              href={`/docs/${page.slug}/${id ? `#${id}` : ''}`}
              onClick={() => dialog.current?.close()}
            >
              {id && <small>{page.title}</small>}
              {title}
            </a>
          ))}
        </div>
      </dialog>
    </>
  );
}

export function CodeBlock({ children }: { children: React.ReactNode }) {
  const block = useRef<HTMLPreElement>(null);
  const [label, setLabel] = useState('Copy');
  return (
    <div className="code-block">
      <button
        onClick={async () => {
          try {
            await navigator.clipboard.writeText(block.current?.textContent ?? '');
            setLabel('Copied');
          } catch {
            setLabel('Select text to copy');
          }
          setTimeout(() => setLabel('Copy'), 2200);
        }}
        aria-live="polite"
      >
        {label}
      </button>
      <pre ref={block}>{children}</pre>
    </div>
  );
}
