import { RootProvider } from 'fumadocs-ui/provider/next';
import { DocsLayout } from 'fumadocs-ui/layouts/docs';
import { source } from './source';
import './style.css';

export const metadata = { title: 'Documentation · Omnipotent' };

export default function Layout({ children }: { children: React.ReactNode }) {
  return <html lang="en"><body className="flex min-h-screen flex-col">
    <RootProvider search={{ enabled: false }} theme={{ enabled: false }}>
      <DocsLayout tree={source.getPageTree()} nav={{ title: 'omnipotent.', url: '/' }}
        links={[{ text: 'Home', url: '/', external: true }, { text: 'Workbench', url: '/workbench.html', external: true }]}>
        {children}
      </DocsLayout>
    </RootProvider>
  </body></html>;
}
