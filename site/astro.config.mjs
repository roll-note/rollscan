// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

import { REPO_URL, SITE_URL, sidebar } from './scripts/docs-map.mjs';
import { sync, watchedFiles } from './scripts/sync.mjs';

/** Copies the repository's docs into the site before each build, and on change in dev. */
const repoContent = {
	name: 'rollscan-repo-content',
	hooks: {
		/** @param {{ addWatchFile: (path: string) => void }} options */
		'astro:config:setup': ({ addWatchFile }) => {
			sync();
			for (const file of watchedFiles()) addWatchFile(file);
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
			social: [{ icon: 'forgejo', label: 'Source code on Forgejo', href: REPO_URL }],
			sidebar: sidebar(),
			customCss: ['./src/styles/starlight.css'],
			components: {
				SiteTitle: './src/components/starlight/SiteTitle.astro',
				SocialIcons: './src/components/starlight/SocialIcons.astro',
				ThemeProvider: './src/components/starlight/ThemeProvider.astro',
				ThemeSelect: './src/components/starlight/ThemeSelect.astro',
			},
			head: [
				{ tag: 'meta', attrs: { name: 'theme-color', content: '#111111' } },
				{ tag: 'meta', attrs: { property: 'og:image', content: `${SITE_URL}/og.png` } },
				{ tag: 'meta', attrs: { name: 'twitter:card', content: 'summary_large_image' } },
			],
			expressiveCode: {
				themes: ['github-dark-default'],
				styleOverrides: { borderRadius: '10px', codeFontFamily: 'var(--font-mono)' },
			},
		}),
	],
	vite: {
		// The site reads the app's tokens and fonts (ui/) and pictures from the repository.
		server: { fs: { allow: ['..'] } },
		// three.js (about 700 kB) is one chunk, loaded only when a 3D view is about to show.
		build: { chunkSizeWarningLimit: 800 },
	},
});
