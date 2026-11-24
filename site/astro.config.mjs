// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

import { UMAMI } from './scripts/analytics.mjs';
import { SITE_URL, sidebar } from './scripts/docs-map.mjs';
import { sync, watchedFiles, watchedFolders } from './scripts/sync.mjs';

/**
 * Copies the repository's docs into the site before each build. What the site reads from
 * the repository lives outside site/, where Vite does not watch: in `pnpm dev`, a changed
 * doc is copied again, and a picture or a part added or removed shows up without a restart.
 * @type {import('astro').AstroIntegration}
 */
const repoContent = {
	name: 'rollscan-repo-content',
	hooks: {
		'astro:config:setup': ({ updateConfig }) => {
			sync();
			updateConfig({
				vite: {
					plugins: [
						{
							name: 'rollscan-repo-watch',
							configureServer(server) {
								const docs = new Set(watchedFiles());
								server.watcher.add([...docs, ...watchedFolders()]);
								server.watcher.on('all', (event, file) => {
									const part = (event === 'add' || event === 'unlink') && file.endsWith('.stl');
									if (!docs.has(file) && !part) return;
									// A doc half-way through an edit can point to a file that is not
									// there yet: say so, and keep serving.
									try {
										sync();
									} catch (error) {
										server.config.logger.error(
											error instanceof Error ? error.message : String(error),
										);
									}
								});
							},
						},
					],
				},
			});
		},
	},
};

export default defineConfig({
	site: SITE_URL,
	trailingSlash: 'always',
	integrations: [
		repoContent,
		starlight({
			title: 'Rollscan',
			description:
				'An open-source, 3D-printed film scanner: an Arduino advances the film, your camera shoots every frame, and the software centers each one by itself.',
			favicon: '/favicon.svg',
			sidebar: sidebar(),
			customCss: ['./src/styles/starlight.css'],
			components: {
				Header: './src/components/starlight/Header.astro',
				Sidebar: './src/components/starlight/Sidebar.astro',
				MobileMenuFooter: './src/components/starlight/MobileMenuFooter.astro',
				Footer: './src/components/starlight/Footer.astro',
				ThemeProvider: './src/components/starlight/ThemeProvider.astro',
			},
			head: [
				{ tag: 'meta', attrs: { name: 'theme-color', content: '#111111' } },
				{ tag: 'meta', attrs: { property: 'og:image', content: `${SITE_URL}/og.png` } },
				{ tag: 'meta', attrs: { name: 'twitter:card', content: 'summary_large_image' } },
				{ tag: 'script', attrs: UMAMI },
			],
			expressiveCode: {
				themes: ['github-dark-default'],
				// Code sits on the site's own greys, in a plain box: no window bar, no shadow.
				defaultProps: { frame: 'code' },
				styleOverrides: {
					borderRadius: 'var(--radius-md)',
					borderColor: 'var(--color-paper-4)',
					codeBackground: 'var(--color-paper-2)',
					codeFontFamily: 'var(--font-mono)',
					frames: { shadowColor: 'transparent', frameBoxShadowCssValue: 'none' },
				},
			},
		}),
	],
	vite: {
		// The site reads the brand's tokens and fonts (brand/) and pictures from the repository.
		server: { fs: { allow: ['..'] } },
		// three.js (about 700 kB) is one chunk, loaded only when a 3D view is about to show.
		build: { chunkSizeWarningLimit: 800 },
	},
});
