// Copies what the site shows from the repository into the site, before Astro builds it:
// the documentation pages (scripts/docs-map.mjs), the pictures they show, the STL files
// for the 3D views, the icon and the install scripts. Everything written here is ignored
// by git (site/.gitignore); the repository's own files stay the only source.
//
// Links between the pages are rewritten for the site: a link to another page becomes a
// link to that page on the site, a picture is handed to Astro (which resizes it), and a
// link to any other file of the repository goes to that file on Forgejo. A link or a
// picture that points to nothing stops the build.
import {
	cpSync,
	existsSync,
	mkdirSync,
	readFileSync,
	readdirSync,
	rmSync,
	writeFileSync,
} from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { DOC_PAGES, REPO_URL, SITE_URL } from './docs-map.mjs';

const SITE = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
export const REPO = path.resolve(SITE, '..');

const DOCS_OUT = path.join(SITE, 'src/content/docs/docs');
const ASSETS_OUT = path.join(SITE, 'src/assets/repo');
const PUBLIC_OUT = path.join(SITE, 'public/repo');

const IMAGE = /\.(png|jpe?g|gif|webp|avif|svg)$/i;

/** The repository files a change to should rebuild the site in `astro dev`. */
export function watchedFiles() {
	return [...DOC_PAGES.map((p) => path.join(REPO, p.source)), path.join(REPO, 'README.md')];
}

/** The repository folders whose files the site reads directly: pictures and STL files. */
export function watchedFolders() {
	return ['docs/images', 'hardware/images', 'hardware/stl'].map((dir) => path.join(REPO, dir));
}

export function sync() {
	checkEveryDocIsListed();

	rmSync(ASSETS_OUT, { recursive: true, force: true });
	rmSync(PUBLIC_OUT, { recursive: true, force: true });
	mkdirSync(DOCS_OUT, { recursive: true });
	for (const name of readdirSync(DOCS_OUT)) {
		if (name.endsWith('.md')) rmSync(path.join(DOCS_OUT, name));
	}

	for (const page of DOC_PAGES) {
		const markdown = readFileSync(path.join(REPO, page.source), 'utf8');
		writeFileSync(path.join(DOCS_OUT, `${page.slug}.md`), toPage(markdown, page));
	}

	cpSync(path.join(REPO, 'hardware/stl'), path.join(PUBLIC_OUT, 'hardware/stl'), {
		recursive: true,
	});
	cpSync(path.join(REPO, 'icons/icon.svg'), path.join(SITE, 'public/favicon.svg'));
	// Served at the site's root, for `curl -fsSL https://scan.roll-note.com/install.sh | sh`
	// and `irm https://scan.roll-note.com/install.ps1 | iex`.
	cpSync(path.join(REPO, 'packaging/install.sh'), path.join(SITE, 'public/install.sh'));
	cpSync(path.join(REPO, 'packaging/windows/install.ps1'), path.join(SITE, 'public/install.ps1'));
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
				'add it to DOC_PAGES in site/scripts/docs-map.mjs.',
		);
	}
}

/** One repository Markdown file as a Starlight page: front matter, then the body. */
function toPage(markdown, page) {
	const lines = markdown.replace(/\r\n/g, '\n').split('\n');
	let title = page.title;
	let description = '';
	let fence = null;
	let headingRemoved = false;
	const body = [];

	for (let i = 0; i < lines.length; i++) {
		const line = lines[i];
		const marker = line.match(/^\s*(```+|~~~+)/);
		if (marker) {
			if (!fence) fence = marker[1];
			else if (line.trim().startsWith(fence)) fence = null;
			body.push(line);
			continue;
		}
		if (fence) {
			body.push(line);
			continue;
		}
		// The page's own title: Starlight shows it from the front matter.
		if (!headingRemoved && /^# /.test(line)) {
			title ??= line.slice(2).trim();
			headingRemoved = true;
			if (lines[i + 1] === '') i++;
			continue;
		}
		if (!description && headingRemoved && isProse(line)) {
			description = paragraphAt(lines, i);
		}
		body.push(rewriteLine(line, page.source));
	}
	if (!title) throw new Error(`${page.source} has no "# Title" line.`);

	const front = [
		'---',
		`title: ${JSON.stringify(title)}`,
		description && `description: ${JSON.stringify(description)}`,
		`editUrl: ${JSON.stringify(`${REPO_URL}/_edit/main/${page.source}`)}`,
		'---',
		`<!-- Generated from ${page.source} by site/scripts/sync.mjs. Edit that file, not this one. -->`,
	].filter(Boolean);
	return `${front.join('\n')}\n\n${body.join('\n')}`;
}

function isProse(line) {
	return /^[A-Za-z*_[`"]/.test(line) && !/^\[.*\]:/.test(line) && !line.startsWith('![');
}

/** The paragraph starting at line `i`, as plain text, cut to fit a meta description. */
function paragraphAt(lines, i) {
	const words = [];
	for (let j = i; j < lines.length && lines[j].trim() !== ''; j++) words.push(lines[j].trim());
	const text = words
		.join(' ')
		.replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1')
		.replace(/[*_`]/g, '')
		.replace(/\s+/g, ' ')
		.trim();
	if (text.length <= 160) return text;
	return `${text.slice(0, 157).replace(/\s+\S*$/, '')}…`;
}

/** Rewrites the links of one line. Code spans are matched first and left alone. */
function rewriteLine(line, source) {
	return line.replace(
		/(`+)[^`]*?\1|(!?)\[((?:`[^`]*`|[^\]`])*)\]\(([^)\s]+)((?:\s+"[^"]*")?)\)/g,
		(match, code, bang, text, target, title) => {
			if (code) return match;
			const url = bang ? imageUrl(target, source) : linkUrl(target, source);
			return `${bang}[${text}](${url}${title})`;
		},
	);
}

function resolveInRepo(target, source) {
	const resolved = path.posix.normalize(path.posix.join(path.posix.dirname(source), target));
	if (resolved.startsWith('..'))
		throw new Error(`${source}: "${target}" points outside the repository.`);
	if (!existsSync(path.join(REPO, resolved))) {
		throw new Error(`${source}: "${target}" points to ${resolved}, which does not exist.`);
	}
	return resolved.replace(/\/$/, '');
}

function linkUrl(target, source) {
	if (target.startsWith('#')) return target;
	// A link to this website from the docs (written for Forgejo) stays on the website.
	if (target.startsWith(`${SITE_URL}/`)) return target.slice(SITE_URL.length);
	if (/^[a-z][a-z0-9+.-]*:/i.test(target)) return target;

	const [file, hash] = target.split('#');
	const resolved = resolveInRepo(file, source);
	const anchor = hash ? `#${hash}` : '';
	const page = DOC_PAGES.find((p) => p.source === resolved);
	if (page) return `/docs/${page.slug}/${anchor}`;
	if (resolved === 'README.md') return '/';
	return `${REPO_URL}/src/branch/main/${resolved}${anchor}`;
}

function imageUrl(target, source) {
	if (/^[a-z][a-z0-9+.-]*:/i.test(target)) return target;
	const resolved = resolveInRepo(target, source);
	if (!IMAGE.test(resolved))
		throw new Error(`${source}: "${target}" is shown as a picture but is not one.`);
	const dest = path.join(ASSETS_OUT, resolved);
	mkdirSync(path.dirname(dest), { recursive: true });
	cpSync(path.join(REPO, resolved), dest);
	return path.relative(DOCS_OUT, dest).split(path.sep).join('/');
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
	sync();
	console.log(`Synced ${DOC_PAGES.length} pages from ${REPO}`);
}
