// The project's self-hosted Umami counts page views and a few clicks (see the privacy
// page, src/pages/privacy.astro). No cookies, no IP address kept, nothing shared. Loaded
// on every page: by Starlight's `head` (astro.config.mjs) and by the home page's layout
// (src/layouts/Site.astro).

/** The script tag's attributes. Visits to other hosts (`pnpm dev`, `pnpm preview`) aren't counted. */
export const UMAMI = {
	defer: true,
	src: 'https://umami.eliottbidault.fr/script.js',
	'data-website-id': 'e8d76358-a113-4889-adbd-82412956170c',
	'data-domains': 'scan.roll-note.com',
};
