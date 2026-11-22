import { REPO_URL } from '../../scripts/docs-map.mjs';

/** The site's main destinations, in the header of every page. */
export const NAV = [
	{ label: 'Docs', href: '/docs/' },
	{ label: 'Hardware', href: '/hardware/' },
	{ label: 'Download', href: '/download/' },
	{ label: 'Changelog', href: '/changelog/' },
];

/** Whether the page at `path` belongs to the header link `href`. */
export const isCurrent = (path: string, href: string) => path.startsWith(href);

export { REPO_URL };
