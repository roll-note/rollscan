// The documentation pages, read from the repository's Markdown files (src/lib/docs-map.ts)
// when the site is built: `pnpm dev` shows a changed doc on the next reload.
//
// Links are rewritten for the site: a link to another page goes to that page on the site, a
// picture is resized (images.ts), and a link to any other file of the repository goes to
// that file on Forgejo. A link or a picture that points to nothing stops the build.
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import path from 'node:path';

import {
	DOC_PAGES,
	GROUPS,
	REPO_URL,
	SITE_PAGES,
	SITE_URL,
	type DocPage,
	type NavLink,
} from '#lib/docs-map.js';
import { picture } from './images';
import { render, type Rendered, safeUrl } from './markdown';
import { REPO } from './repo';

export interface DocMeta extends DocPage {
	title: string;
	label: string;
	href: string;
	editUrl: string;
}

const read = (source: string) => readFileSync(path.join(REPO, source), 'utf8');

/** Every page listed, with its title: the file's own "# Title" unless the map gives one. */
export function docs(): DocMeta[] {
	checkEveryDocIsListed();
	return DOC_PAGES.map((page) => {
		const title =
			page.title ??
			read(page.source)
				.match(/^# (.+)$/m)?.[1]
				.trim();
		if (!title) throw new Error(`${page.source} has no "# Title" line.`);
		return {
			...page,
			title,
			label: page.label ?? title,
			href: `/docs/${page.slug}/`,
			editUrl: `${REPO_URL}/_edit/main/${page.source}`,
		};
	});
}

/** The docs menu: the overview, then each group, its pages from the repository first. */
export function nav(): { group: string; items: NavLink[] }[] {
	const pages = docs();
	return [
		{ group: '', items: [{ label: 'Overview', href: '/docs/' }] },
		...GROUPS.map((group) => ({
			group,
			items: [
				...pages.filter((p) => p.group === group).map(({ label, href }) => ({ label, href })),
				...SITE_PAGES.filter((p) => p.group === group).map(({ label, href }) => ({ label, href })),
			],
		})),
	];
}

export async function renderDoc(slug: string): Promise<{ meta: DocMeta; doc: Rendered }> {
	const meta = docs().find((p) => p.slug === slug);
	if (!meta) throw new Error(`No doc page "${slug}" in src/lib/docs-map.ts.`);
	const doc = await render(read(meta.source), {
		title: true,
		link: (url) => linkUrl(url, meta.source),
		picture: (src) => picture(resolveInRepo(src, meta.source)),
	});
	return { meta, doc };
}

function checkEveryDocIsListed() {
	const listed = new Set(DOC_PAGES.map((p) => p.source));
	const missing = readdirSync(path.join(REPO, 'docs'))
		.filter((name) => name.endsWith('.md'))
		.map((name) => `docs/${name}`)
		.filter((source) => !listed.has(source));
	if (missing.length) {
		throw new Error(
			`${missing.join(', ')} ${missing.length > 1 ? 'are' : 'is'} not on the website: ` +
				'add it to DOC_PAGES in site/src/lib/docs-map.ts.',
		);
	}
}

function resolveInRepo(target: string, source: string): string {
	const resolved = path.posix.normalize(path.posix.join(path.posix.dirname(source), target));
	if (resolved.startsWith('..'))
		throw new Error(`${source}: "${target}" points outside the repository.`);
	if (!existsSync(path.join(REPO, resolved))) {
		throw new Error(`${source}: "${target}" points to ${resolved}, which does not exist.`);
	}
	return resolved.replace(/\/$/, '');
}

function linkUrl(target: string, source: string): string {
	if (target.startsWith('#')) return target;
	// A link to this website from the docs (written for Forgejo) stays on the website.
	if (target.startsWith(`${SITE_URL}/`)) return target.slice(SITE_URL.length);
	if (!safeUrl(target)) {
		throw new Error(`${source}: "${target}" is not a link to a file, http, https or mailto.`);
	}
	if (/^[a-z][a-z0-9+.-]*:/i.test(target)) return target;

	const [file, hash] = target.split('#');
	const resolved = resolveInRepo(decodeURI(file), source);
	const anchor = hash ? `#${hash}` : '';
	const page = DOC_PAGES.find((p) => p.source === resolved);
	if (page) return `/docs/${page.slug}/${anchor}`;
	if (resolved === 'README.md') return '/';
	return `${REPO_URL}/src/branch/main/${resolved}${anchor}`;
}
