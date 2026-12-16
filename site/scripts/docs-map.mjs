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

export const GROUPS = ['Start here', 'Hardware', 'Scanning', 'Under the hood', 'Project'];

/** @type {DocPage[]} */
export const DOC_PAGES = [
	{ source: 'docs/build-guide.md', slug: 'build-guide', group: 'Start here' },
	{ source: 'docs/installation.md', slug: 'installation', group: 'Start here' },
	{ source: 'docs/using-the-app.md', slug: 'using-the-app', group: 'Start here' },
	{
		source: 'hardware/README.md',
		slug: 'printed-parts',
		title: 'Printed parts',
		group: 'Hardware',
	},
	{
		source: 'docs/negative-conversion.md',
		slug: 'negative-conversion',
		label: 'Negative to positive',
		group: 'Scanning',
	},
	{ source: 'docs/troubleshooting.md', slug: 'troubleshooting', group: 'Scanning' },
	{ source: 'docs/command-line.md', slug: 'command-line', group: 'Under the hood' },
	{ source: 'docs/how-it-works.md', slug: 'how-it-works', group: 'Under the hood' },
	{
		source: 'docs/frame-detection.md',
		slug: 'frame-detection',
		label: 'Frame detection',
		group: 'Under the hood',
	},
	{ source: 'CONTRIBUTING.md', slug: 'contributing', title: 'Contributing', group: 'Project' },
];

/** Pages of the site that are not Markdown from the repository, by sidebar group. */
export const SITE_PAGES = [
	{ label: 'Parts in 3D', link: '/hardware/', group: 'Hardware' },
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
