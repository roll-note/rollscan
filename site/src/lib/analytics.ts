// The project's self-hosted Umami counts page views and a few clicks (see the privacy page,
// src/routes/privacy/+page.svelte). No cookies, no IP address kept, nothing shared. Loaded on
// every page by src/routes/+layout.svelte.

/** The script tag's attributes. Visits to other hosts (`pnpm dev`, `pnpm preview`) aren't counted. */
export const UMAMI = {
	src: 'https://umami.eliottbidault.fr/script.js',
	websiteId: 'e8d76358-a113-4889-adbd-82412956170c',
	domains: 'scan.roll-note.com',
};

/** Counts a click Umami can't see from a `data-umami-event` attribute. */
export function track(event: string, data?: Record<string, string>) {
	window.umami?.track(event, data);
}
