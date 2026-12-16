// @ts-check
import { defineConfig } from 'astro/config';
import sitemap from '@astrojs/sitemap';

export default defineConfig({
  site: 'https://today20092.github.io',
  base: '/podcast-bleed-reducer',
  trailingSlash: 'always',
  integrations: [sitemap()],
});
