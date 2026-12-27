import { notFound } from 'next/navigation';
import { DocsPage, DocsBody, DocsTitle, DocsDescription } from 'fumadocs-ui/layouts/docs/page';
import { source } from '../source';

export function generateStaticParams() {
  return [{ slug: [] }, ...source.generateParams().filter(({ slug }) => slug.length)];
}

export default async function Page({ params }: { params: Promise<{ slug?: string[] }> }) {
  const { slug } = await params;
  const page = source.getPage(slug);
  if (!page) {
    if (slug?.length) notFound();
    return <DocsPage full>
      <DocsTitle>Documentation</DocsTitle>
      <DocsDescription>Guides aren’t published yet. In the meantime, you can try the device in your browser.</DocsDescription>
      <a className="text-fd-primary underline underline-offset-4" href="/workbench.html">Open Workbench ↗</a>
    </DocsPage>;
  }
  const { body: Body, toc } = await page.data.load();
  return <DocsPage toc={toc}>
    <DocsTitle>{page.data.title}</DocsTitle>
    <DocsDescription>{page.data.description}</DocsDescription>
    <DocsBody><Body /></DocsBody>
  </DocsPage>;
}
