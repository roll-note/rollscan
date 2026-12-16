import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

export default defineConfig({
	plugins: [
		// Every page is built to a file (src/routes/+layout.ts) and served by nginx. The build
		// starts from every route and follows the links to the pictures and the STL files.
		sveltekit({ adapter: adapter() }),
	],
	server: {
		// The site reads the docs, the hardware files and the brand from the repository.
		fs: { allow: ['..'] },
	},
	build: {
		// three.js (about 700 kB) is one chunk, loaded only when a 3D view is about to show.
		chunkSizeWarningLimit: 800,
	},
});
