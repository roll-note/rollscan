// Markdown to HTML, for the docs (docs.ts) and the release notes (forgejo.ts): GitHub's
// Markdown, headings with ids that link to themselves, code coloured by Shiki, pictures
// resized (images.ts). Raw HTML in the Markdown is not passed through.
import type { Element, Root as HtmlRoot } from 'hast';
import { toString as htmlText } from 'hast-util-to-string';
import type { Root as MdRoot } from 'mdast';
import { toString as mdText } from 'mdast-util-to-string';
import rehypeSlug from 'rehype-slug';
import rehypeStringify from 'rehype-stringify';
import remarkGfm from 'remark-gfm';
import remarkParse from 'remark-parse';
import remarkRehype from 'remark-rehype';
import { bundledLanguages, createHighlighter, type BundledLanguage } from 'shiki';
import { unified } from 'unified';
import { visit } from 'unist-util-visit';

import type { Picture } from './images';

export const CODE_THEME = 'github-dark-default';
const highlighter = createHighlighter({
	themes: [CODE_THEME],
	langs: ['bash', 'sh', 'powershell', 'python', 'rust', 'toml', 'json', 'ini'],
});

const bundled = (lang: string): lang is BundledLanguage => lang in bundledLanguages;

export interface Heading {
	depth: number;
	id: string;
	text: string;
}

export interface Rendered {
	html: string;
	/** The h2 and h3, for the page's contents. */
	headings: Heading[];
	/** The first "# Title", taken out of the page when `title` is set. */
	title?: string;
	/** The first paragraph, as plain text cut to fit a meta description. */
	description: string;
}

export interface Options {
	/** Rewrites the target of each link. */
	link?: (url: string) => string;
	/** A picture's attributes, from its `src` in the Markdown. */
	picture?: (src: string) => Promise<Picture>;
	/** Takes the first "# Title" out of the page, to show it in the page's own header. */
	title?: boolean;
	/** Moves every heading down this many levels: release notes sit under the release's own. */
	shift?: number;
	/** Put before each heading's id, so several documents on one page keep theirs apart. */
	idPrefix?: string;
}

/**
 * Whether a link or a picture may keep this address: a relative one, an anchor, or http, https
 * or mailto. Anything else ("javascript:") could run code on the page. Spaces and control
 * characters are ignored, as browsers ignore them in "java\tscript:".
 */
export function safeUrl(url: string): boolean {
	const scheme = /^([a-z][a-z0-9+.-]*):/i.exec(url.replace(/[\u0000-\u0020]/g, ''))?.[1];
	return !scheme || /^(https?|mailto)$/i.test(scheme);
}

/** Shiki's colours for `code` in `lang` (plain text for a language it doesn't know). */
export async function highlight(code: string, lang: string): Promise<Element> {
	const hl = await highlighter;
	if (bundled(lang) && !hl.getLoadedLanguages().includes(lang)) await hl.loadLanguage(lang);
	const root = hl.codeToHast(code.replace(/\n$/, ''), {
		lang: bundled(lang) ? lang : 'text',
		theme: CODE_THEME,
	});
	const pre = root.children[0];
	if (pre?.type !== 'element') throw new Error('Shiki returned no <pre>.');
	// The block sits on the site's own viewer black (global.css), not the theme's blue-black.
	delete pre.properties.style;
	return pre;
}

/** Shiki's HTML for `code`, for the commands written in the pages themselves. */
export async function highlightHtml(code: string, lang: string): Promise<string> {
	return unified()
		.use(rehypeStringify)
		.stringify({ type: 'root', children: [await highlight(code, lang)] });
}

export async function render(markdown: string, options: Options = {}): Promise<Rendered> {
	const md = unified().use(remarkParse).use(remarkGfm).parse(markdown) as MdRoot;

	let title: string | undefined;
	if (options.title) {
		const at = md.children.findIndex((n) => n.type === 'heading' && n.depth === 1);
		if (at >= 0) {
			title = mdText(md.children[at]);
			md.children.splice(at, 1);
		}
	}
	const first = md.children.find((n) => n.type === 'paragraph' && n.children[0]?.type !== 'image');
	const description = first ? cut(mdText(first).replace(/\s+/g, ' ').trim()) : '';

	visit(md, (node) => {
		if ((node.type === 'link' || node.type === 'definition') && options.link) {
			node.url = options.link(node.url);
		}
		if (node.type === 'heading' && options.shift) {
			node.depth = Math.min(6, node.depth + options.shift) as typeof node.depth;
		}
	});

	const html = (await unified()
		.use(remarkRehype)
		.use(rehypeSlug, { prefix: options.idPrefix })
		.run(md)) as HtmlRoot;

	const headings: Heading[] = [];
	const pictures: Promise<void>[] = [];
	const blocks: { code: Element; index: number; parent: Element | HtmlRoot }[] = [];
	visit(html, 'element', (el, index, parent) => {
		// Checked here, where reference-style links have their address too. The text stays; the
		// docs refuse such a link before this (docs.ts), naming the file.
		for (const name of ['href', 'src']) {
			const url = el.properties[name];
			if (typeof url === 'string' && !safeUrl(url)) delete el.properties[name];
		}
		const id = el.properties.id;
		if (/^h[2-6]$/.test(el.tagName) && typeof id === 'string') {
			const depth = Number(el.tagName[1]);
			if (depth <= 3) headings.push({ depth, id, text: htmlText(el) });
			// The heading links to itself, so a section can be shared.
			el.children = [
				{ type: 'element', tagName: 'a', properties: { href: `#${id}` }, children: el.children },
			];
		}
		if (el.tagName === 'img' && typeof el.properties.src === 'string') {
			const src = el.properties.src;
			if (options.picture) {
				pictures.push(
					options.picture(src).then((p) => {
						Object.assign(el.properties, {
							src: p.src,
							srcSet: p.srcset,
							sizes: '(max-width: 48rem) 100vw, 46rem',
							width: p.width,
							height: p.height,
						});
					}),
				);
			}
			el.properties.loading = 'lazy';
			el.properties.decoding = 'async';
		}
		if (el.tagName === 'pre' && parent && index !== undefined) {
			const code = el.children[0];
			if (code?.type === 'element' && code.tagName === 'code') blocks.push({ code, index, parent });
		}
		// "**Need more?** [the guide](…)" under a step of the quick start: shown as a small link
		// to the page that says more (global.css, .prose .more).
		const first = el.children[0];
		if (
			el.tagName === 'p' &&
			first?.type === 'element' &&
			first.tagName === 'strong' &&
			htmlText(first).trim() === 'Need more?'
		) {
			el.properties.className = ['more'];
		}
	});
	await Promise.all(pictures);
	await Promise.all(
		blocks.map(async ({ code, index, parent }) => {
			const names = code.properties.className;
			const lang = Array.isArray(names) ? String(names[0] ?? '').replace(/^language-/, '') : '';
			parent.children[index] = await highlight(htmlText(code), lang);
		}),
	);

	return {
		html: unified().use(rehypeStringify).stringify(html),
		headings,
		title,
		description,
	};
}

/** Cut to fit a meta description. */
function cut(text: string): string {
	if (text.length <= 160) return text;
	return `${text.slice(0, 157).replace(/\s+\S*$/, '')}…`;
}
