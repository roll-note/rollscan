// Which Markdown files of the repository become documentation pages, and where they go.
// The repository's files stay the source: src/lib/server/docs.ts reads them when the site is
// built. Every docs/*.md must be listed here (docs/development/ excepted), so that a new page
// is placed on purpose rather than left out by accident.

export const REPO_URL = 'https://forgejo.eliottbidault.fr/RollNote/rollscan';
export const SITE_URL = 'https://scan.roll-note.com';

export const GROUPS = ['Get started', 'Guides', 'In depth', 'Project'] as const;
export type Group = (typeof GROUPS)[number];

export interface DocPage {
	/** The file, from the repository root. */
	source: string;
	slug: string;
	/** The page's title, when the file's own "# Title" doesn't suit the site. */
	title?: string;
	/** The page's name in the docs menu and the previous/next links, when its title is too long. */
	label?: string;
	group: Group;
}

export interface NavLink {
	label: string;
	href: string;
}

export const DOC_PAGES: DocPage[] = [
	{ source: 'docs/quick-start.md', slug: 'quick-start', group: 'Get started' },
	{ source: 'docs/build-guide.md', slug: 'build-guide', group: 'Guides' },
	{ source: 'docs/installation.md', slug: 'installation', group: 'Guides' },
	{ source: 'docs/using-the-app.md', slug: 'using-the-app', group: 'Guides' },
	{ source: 'docs/negative-conversion.md', slug: 'negative-conversion', group: 'Guides' },
	{
		source: 'docs/troubleshooting.md',
		slug: 'troubleshooting',
		label: 'Fix a problem',
		group: 'Guides',
	},
	{
		source: 'hardware/README.md',
		slug: 'printed-parts',
		title: 'Printed parts',
		label: 'Print the parts',
		group: 'Guides',
	},
	{
		source: 'docs/scanner-in-depth.md',
		slug: 'scanner-in-depth',
		label: 'The scanner',
		group: 'In depth',
	},
	{ source: 'docs/app-in-depth.md', slug: 'app-in-depth', label: 'The app', group: 'In depth' },
	{
		source: 'docs/installing-in-depth.md',
		slug: 'installing-in-depth',
		label: 'Installing',
		group: 'In depth',
	},
	{
		source: 'docs/how-it-works.md',
		slug: 'how-it-works',
		label: 'How scanning works',
		group: 'In depth',
	},
	{ source: 'docs/how-convert-works.md', slug: 'how-convert-works', group: 'In depth' },
	{
		source: 'docs/frame-detection.md',
		slug: 'frame-detection',
		label: 'Frame detection',
		group: 'In depth',
	},
	{ source: 'docs/command-line.md', slug: 'command-line', group: 'In depth' },
	{
		source: 'CONTRIBUTING.md',
		slug: 'contributing',
		title: 'Contributing',
		label: 'Contribute',
		group: 'Project',
	},
];

/** Pages of the site that are not Markdown from the repository, by group of the docs menu. */
export const SITE_PAGES: { label: string; href: string; group: Group }[] = [
	{ label: 'Parts in 3D', href: '/hardware/', group: 'Guides' },
	{ label: 'Download', href: '/download/', group: 'Project' },
	{ label: 'Changelog', href: '/changelog/', group: 'Project' },
	{ label: 'Status and roadmap', href: '/status/', group: 'Project' },
];

/** The site's main destinations, in the header of every page. */
export const NAV = [
	{ label: 'Docs', href: '/docs/' },
	{ label: 'Hardware', href: '/hardware/' },
	{ label: 'Download', href: '/download/' },
	{ label: 'Changelog', href: '/changelog/' },
];
