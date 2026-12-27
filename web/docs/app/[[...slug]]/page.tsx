import { notFound } from 'next/navigation';
import { source } from '../source';
import { chapters, sections } from '../chapters.mjs';
import { CodeBlock, Icon } from '../navigation';

type Route = { params: Promise<{ slug?: string[] }> };
export function generateStaticParams() {
  return [{ slug: [] }, ...chapters.map((id) => ({ slug: [id] }))];
}
export async function generateMetadata({ params }: Route) {
  const { slug } = await params;
  if (slug?.length) {
    const page = source.getPage(slug);
    return { title: page?.data.title, description: page?.data.description };
  }
  return {
    description: 'Set up Omnipotent, manage collections and use your library away from the internet.',
  };
}

const journeys = [
  ['bom', 'Explore the electronics', 'Find parts on four boards and inspect the schematics.'],
  [
    'architecture',
    'How the software fits together',
    'Follow the search application from the browser to a library host.',
  ],
  [
    'entrypoints',
    'Explore the entrypoints',
    'Choose an application or firmware build and inspect its modules.',
  ],
  ['omnibin', 'Inside OMNIBIN', 'Follow the byte offsets from a collection header to a single article.'],
  ['ranking', 'How search works', 'Trace a query from its embedding to a ranked set of passages.'],
  ['protocols', 'Connect a client', 'Compare the HTTP, OPDS and MCP interfaces and their limits.'],
] as const;
function Overview() {
  return (
    <div className="overview">
      <div className="intro">
        <div className="intro-copy">
          <div className="eyebrow">Documentation</div>
          <h1>Field manual</h1>
          <p>Get to know the hardware, firmware and search engine behind a pocket-sized offline library.</p>
          <a className="action" href="/docs/start/">
            Get started <span>→</span>
          </a>
        </div>
        <div className="drawing" aria-hidden="true">
          <img src="/assets/images/model-ready.webp" alt="" width="1000" height="1200" />
        </div>
      </div>
      <section className="journeys">
        <h2>Explore the system</h2>
        <div>
          {journeys.map(([slug, title, text]) => (
            <a key={slug} href={`/docs/${slug}/`}>
              <Icon name={slug} />
              <div>
                <h3>
                  {title} <span>→</span>
                </h3>
                <p>{text}</p>
              </div>
            </a>
          ))}
        </div>
      </section>
      <section className="reference">
        <h2>Using the library</h2>
        {sections[0].pages.slice(1).map((id) => {
          const page = source.getPage([id])!;
          return (
            <a key={id} href={`/docs/${id}/`}>
              <strong>{page.data.title}</strong>
              <span>{page.data.description}</span>
              <b>→</b>
            </a>
          );
        })}
      </section>
    </div>
  );
}

export default async function Page({ params }: Route) {
  const { slug } = await params;
  if (!slug?.length) return <Overview />;
  const page = source.getPage(slug);
  if (!page || slug.length !== 1) notFound();
  const id = slug[0];
  const { body: Body, structuredData } = await page.data.load();
  const group = sections.find((s) => s.pages.includes(id));
  const index = chapters.indexOf(id);
  const next = chapters[index + 1];
  return (
    <div className="reader">
      <div>
        <div className="eyebrow">
          <a href="/docs/">Field manual</a>
          <span>/</span>
          {group?.title}
        </div>
        <article id={`chapter-${id}`}>
          <h1>{page.data.title}</h1>
          <p className="lead">{page.data.description}</p>
          <Body
            components={{
              pre: CodeBlock,
              table: (props) => (
                <div className="table-scroll" tabIndex={0}>
                  <table {...props} />
                </div>
              ),
            }}
          />
        </article>
        <footer>
          <a href={next ? `/docs/${next}/` : '/docs/'}>
            <small>{next ? 'Next chapter' : 'Back to'}</small>
            {next ? source.getPage([next])!.data.title : 'Field manual'} →
          </a>
        </footer>
      </div>
      <aside className="toc">
        <nav aria-label="On this page">
          <h2>On this page</h2>
          {structuredData.headings.map((h) => (
            <a key={h.id} href={`#${h.id}`}>
              {h.content}
            </a>
          ))}
        </nav>
      </aside>
    </div>
  );
}
