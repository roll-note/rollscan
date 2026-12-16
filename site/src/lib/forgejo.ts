// Releases and open issues, read from Forgejo's API when the site is built. Forgejo's API
// sends no CORS headers, so a browser could not read them: the site is rebuilt after each
// release instead (see site/README.md). A failed request stops the build: a download page
// with no downloads on it is worse than no new site.
import { createMarkdownProcessor } from '@astrojs/markdown-remark';

import { REPO_URL } from '../../scripts/docs-map.mjs';

const API = REPO_URL.replace('forgejo.eliottbidault.fr/', 'forgejo.eliottbidault.fr/api/v1/repos/');

async function get<T>(route: string): Promise<T> {
	const res = await fetch(`${API}${route}`, { headers: { accept: 'application/json' } });
	if (!res.ok) throw new Error(`Forgejo answered ${res.status} for ${API}${route}`);
	return res.json() as Promise<T>;
}

export interface Asset {
	name: string;
	size: number;
	url: string;
}

export interface Release {
	tag: string;
	date: Date;
	url: string;
	html: string;
	assets: Asset[];
	/** A release candidate or a test build: in the changelog, never offered as the download. */
	prerelease: boolean;
}

interface ApiRelease {
	tag_name: string;
	published_at: string;
	html_url: string;
	body: string;
	draft: boolean;
	prerelease: boolean;
	assets: { name: string; size: number; browser_download_url: string }[];
}

let releasesOnce: Promise<Release[]> | undefined;

/** Published releases, newest first, with their notes as HTML. */
export function releases(): Promise<Release[]> {
	releasesOnce ??= (async () => {
		const md = await createMarkdownProcessor();
		const list = await get<ApiRelease[]>('/releases?limit=50');
		return Promise.all(
			list
				.filter((r) => !r.draft)
				.map(async (r) => ({
					tag: r.tag_name,
					date: new Date(r.published_at),
					url: r.html_url,
					// The notes' "## New" sits under the release's own heading: one level down, with
					// an id of its own per release. "(#15)" or "(#8, #21)" is an issue or a pull
					// request: link it.
					html: (
						await md.render(
							r.body
								.replace(/^(#{1,5}) /gm, '#$1 ')
								.replace(/(?<=[(\s,])#(\d+)(?=[),\s])/g, `[#$1](${REPO_URL}/issues/$1)`),
						)
					).code.replace(/ id="([^"]+)"/g, ` id="${r.tag_name}-$1"`),
					assets: r.assets.map((a) => ({
						name: a.name,
						size: a.size,
						url: a.browser_download_url,
					})),
					prerelease: r.prerelease,
				})),
		);
	})();
	return releasesOnce;
}

/**
 * What the download page offers, newest first: the releases that are not pre-releases and
 * have files (most releases have none). The install scripts pick the same one.
 */
export async function downloadable(): Promise<Release[]> {
	return (await releases()).filter((r) => !r.prerelease && r.assets.length);
}

export interface Issue {
	number: number;
	title: string;
	url: string;
	labels: string[];
}

/** Open issues (not pull requests): what is planned or known to be missing. */
export async function openIssues(): Promise<Issue[]> {
	const list = await get<
		{ number: number; title: string; html_url: string; labels: { name: string }[] }[]
	>('/issues?state=open&type=issues&limit=50');
	return list.map((i) => ({
		number: i.number,
		title: i.title,
		url: i.html_url,
		labels: i.labels.map((l) => l.name),
	}));
}

export const fileSize = (bytes: number) =>
	bytes < 1e6 ? `${Math.max(1, Math.round(bytes / 1e3))} KB` : `${(bytes / 1e6).toFixed(1)} MB`;
