import { createMDX } from 'fumadocs-mdx/next';

export default createMDX()({ basePath: '/docs', output: 'export', trailingSlash: true });
