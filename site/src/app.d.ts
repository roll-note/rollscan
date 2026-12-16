// See https://svelte.dev/docs/kit/types#app.d.ts
import type { NavLink } from '#lib/docs-map.js';

declare global {
	namespace App {
		interface PageData {
			/** Rollscan's version, from Cargo.toml (the footer). */
			version: string;
			/** The docs menu, on the pages that have it (src/routes/(docs)/+layout.server.ts). */
			nav?: { group: string; items: NavLink[] }[];
		}
	}
	interface Window {
		/** Umami's script (src/lib/analytics.ts), when it loaded: an ad blocker may stop it. */
		umami?: { track(event: string, data?: Record<string, string>): void };
	}
}

export {};
