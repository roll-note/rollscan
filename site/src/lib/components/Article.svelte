<script lang="ts">
	// One page beside the docs menu: its title, its text, and, on a wide screen, the list of
	// its sections when it has enough of them to need one.
	import type { Snippet } from 'svelte';

	import type { NavLink } from '#lib/docs-map.js';
	import type { Heading } from '#lib/server/markdown.js';
	import Meta from './Meta.svelte';

	interface Props {
		title: string;
		description: string;
		/** Under the title, before the text. */
		lede?: Snippet;
		/** The page's sections; listed beside it from three on. */
		toc?: Heading[];
		/** A page of the docs: its file on Forgejo, and the pages before and after it. */
		editUrl?: string;
		prev?: NavLink;
		next?: NavLink;
		/** The width of the docs' text, or the room a page of its own needs (parts, download). */
		wide?: boolean;
		children: Snippet;
	}
	let {
		title,
		description,
		lede,
		toc = [],
		editUrl,
		prev,
		next,
		wide = false,
		children,
	}: Props = $props();
	const contents = $derived(toc.length >= 3 ? toc : []);
</script>

<Meta {title} {description} />

<div class="page" class:has-toc={contents.length > 0}>
	<article class:wide data-pagefind-body>
		<header>
			<h1>{title}</h1>
			{#if lede}<div class="lede">{@render lede()}</div>{/if}
		</header>
		{@render children()}
		{#if editUrl || prev || next}
			<footer>
				{#if prev || next}
					<nav class="pager" aria-label="Previous and next page" data-pagefind-ignore>
						{#if prev}
							<a href={prev.href} rel="prev"><span>Previous</span>{prev.label}</a>
						{/if}
						{#if next}
							<a href={next.href} rel="next" class="next"><span>Next</span>{next.label}</a>
						{/if}
					</nav>
				{/if}
				{#if editUrl}
					<p class="edit" data-pagefind-ignore><a href={editUrl}>Edit this page on Forgejo</a></p>
				{/if}
			</footer>
		{/if}
	</article>

	{#if contents.length}
		<aside class="toc" aria-labelledby="toc-title">
			<h2 id="toc-title">On this page</h2>
			<ul>
				{#each contents as h (h.id)}
					<li class:sub={h.depth > 2}><a href={`#${h.id}`}>{h.text}</a></li>
				{/each}
			</ul>
		</aside>
	{/if}
</div>

<style>
	/* The text in the middle of the room beside the docs menu; on a wide screen its list of
	 * sections sits on its left, and stays in sight while the page scrolls. */
	.page {
		display: grid;
		grid-template-columns: minmax(0, var(--measure));
		justify-content: center;
		gap: var(--space-xl);
		padding: var(--space-2xl) var(--space-xl) var(--space-3xl);
	}
	.page:has(article.wide) {
		grid-template-columns: minmax(0, 64rem);
	}
	article {
		grid-column: -2;
		grid-row: 1;
		min-width: 0;
	}
	header {
		margin-bottom: var(--space-xl);
		padding-bottom: var(--space-lg);
		border-bottom: 1px solid var(--color-rule-2);
	}
	h1 {
		font-size: clamp(2.25rem, 3.4vw, 3.25rem);
		font-weight: 650;
		letter-spacing: -0.04em;
		line-height: 1;
	}
	.lede {
		max-width: var(--measure);
		margin-top: var(--space-xs);
		color: var(--color-ink-2);
		font-size: var(--text-lg);
		line-height: 1.55;
	}
	footer {
		display: grid;
		gap: var(--space-md);
		margin-top: var(--space-2xl);
		padding-top: var(--space-md);
		border-top: 1px solid var(--color-rule-2);
	}
	.pager {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: var(--space-sm);
	}
	.pager a {
		display: grid;
		gap: var(--space-3xs);
		padding: var(--space-xs) var(--space-sm);
		border: 1px solid var(--color-rule-2);
		border-radius: var(--radius-sm);
		color: var(--color-ink);
		font-weight: 500;
		text-decoration: none;
	}
	.pager a:hover {
		border-color: var(--color-rule);
		background: var(--color-paper-3);
	}
	.pager span {
		color: var(--color-muted);
		font-size: var(--text-ui);
		font-weight: 400;
	}
	.pager .next {
		grid-column: 2;
		text-align: end;
	}
	.edit {
		font-size: var(--text-sm);
	}
	.edit a {
		color: var(--color-muted);
	}
	.edit a:hover {
		color: var(--color-ink);
	}

	.toc {
		display: none;
	}
	@media (width >= 80rem) {
		/* The text stays in the middle; the list takes the room on its left, and the room on
		 * the right gives way first when there is not enough for both. */
		.page.has-toc {
			grid-template-columns: minmax(var(--toc-w), 1fr) minmax(0, var(--measure)) minmax(0, 1fr);
		}
		.page.has-toc article {
			grid-column: 2;
		}
		.toc {
			display: block;
			grid-column: 1;
			justify-self: end;
			width: var(--toc-w);
			grid-row: 1;
			position: sticky;
			top: calc(var(--nav-h) + var(--space-2xl));
			align-self: start;
			max-height: calc(100dvh - var(--nav-h) - 2 * var(--space-2xl));
			overflow-y: auto;
		}
	}
	.toc h2 {
		margin-bottom: var(--space-2xs);
		color: var(--color-ink);
		font-size: var(--text-xs);
		font-weight: 600;
		letter-spacing: 0;
	}
	.toc ul {
		margin: 0;
		padding: 0 0 0 var(--space-xs);
		border-left: 1px solid var(--color-rule-2);
		list-style: none;
	}
	.toc li.sub {
		padding-inline-start: var(--space-xs);
	}
	.toc a {
		display: block;
		padding: 0.2rem 0;
		color: var(--color-muted);
		font-size: var(--text-xs);
		line-height: 1.4;
		text-decoration: none;
	}
	.toc a:hover {
		color: var(--color-ink);
	}

	@media (width < 64rem) {
		.page {
			padding: var(--space-lg) var(--space-md) var(--space-xl);
		}
	}
	@media (width < 40rem) {
		.page {
			padding: var(--space-md) var(--space-sm) var(--space-xl);
		}
		h1 {
			font-size: 1.75rem;
		}
	}
</style>
