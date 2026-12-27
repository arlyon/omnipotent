import { Navigation } from './navigation';
import { chapters } from './chapters.mjs';
import { source } from './source';
import './style.css';

export const metadata = {
  title: { default: 'Field manual · Omnipotent', template: '%s · Omnipotent' },
  icons: { icon: '/assets/mark.svg' },
};

export default async function Layout({ children }: { children: React.ReactNode }) {
  const pages = await Promise.all(
    chapters.map(async (slug) => {
      const page = source.getPage([slug]);
      if (!page) throw new Error(`Missing chapter: ${slug}`);
      const { structuredData } = await page.data.load();
      const topics = [
        { id: '', title: page.data.title },
        ...structuredData.headings.map((h) => ({ id: h.id, title: h.content })),
      ];
      return {
        slug,
        title: page.data.title,
        topics: topics.map((topic) => ({
          ...topic,
          text:
            structuredData.contents
              .filter((c) => (c.heading ?? '') === topic.id)
              .map((c) => c.content)
              .join(' ') + (topic.id ? '' : (page.data.description ?? '')),
        })),
      };
    }),
  );
  return (
    <html lang="en">
      <body>
        <a className="skip" href="#content">
          Skip to content
        </a>
        <div className="shell">
          <Navigation pages={pages} />
          <main id="content" tabIndex={-1}>
            {children}
          </main>
        </div>
      </body>
    </html>
  );
}
