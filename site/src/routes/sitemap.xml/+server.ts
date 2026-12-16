import { DOC_PAGES, SITE_PAGES, SITE_URL } from '#lib/docs-map.js';

export const prerender = true;

export const GET = () => {
	const paths = [
		'/',
		'/docs/',
		...DOC_PAGES.map((p) => `/docs/${p.slug}/`),
		...SITE_PAGES.map((p) => p.href),
		'/privacy/',
	];
	const urls = paths.map((p) => `<url><loc>${SITE_URL}${p}</loc></url>`).join('');
	return new Response(
		`<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">${urls}</urlset>`,
		{ headers: { 'content-type': 'application/xml' } },
	);
};
