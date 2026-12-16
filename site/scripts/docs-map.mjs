// Which Markdown files of the repository become documentation pages, and where they go.
// The repository's files stay the source: scripts/sync.mjs copies them into the site at
// build time. Every docs/*.md must be listed here (docs/development/ excepted), so that a
// new page is placed on purpose rather than left out by accident.

/**
 * `label` is the page's name in the sidebar and in the previous/next links, when its title
 * is too long for them.
 * @typedef {{ source: string, slug: string, title?: string, label?: string, group: string }} DocPage
 */

export const REPO_URL = 'https://forgejo.eliottbidault.fr/RollNote/rollscan';
export const SITE_URL = 'https://scan.roll-note.com';

export const GROUPS = ['Get started', 'Guides', 'In depth', 'Project'];

/** @type {DocPage[]} */
export const DOC_PAGES = [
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

/** Pages of the site that are not Markdown from the repository, by sidebar group. */
export const SITE_PAGES = [
	{ label: 'Parts in 3D', link: '/hardware/', group: 'Guides' },
	{ label: 'Download', link: '/download/', group: 'Project' },
	{ label: 'Changelog', link: '/changelog/', group: 'Project' },
	{ label: 'Status and roadmap', link: '/status/', group: 'Project' },
];

/** The Starlight sidebar: the overview, then each group in order. */
export function sidebar() {
	return [
		{ label: 'Overview', slug: 'docs' },
		...GROUPS.map((label) => ({
			label,
			items: [
				...DOC_PAGES.filter((p) => p.group === label).map((p) => ({
					slug: `docs/${p.slug}`,
					...(p.label && { label: p.label }),
				})),
				...SITE_PAGES.filter((p) => p.group === label).map(({ label, link }) => ({ label, link })),
			],
		})),
	];
}
