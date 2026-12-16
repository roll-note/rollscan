<script lang="ts">
	// The search of every page, opened from the bar (Header.svelte), Ctrl K or "/". It reads the
	// Pagefind index the build writes (package.json "build"), so it works on the built site only.
	interface Result {
		url: string;
		title: string;
		/** Pagefind's excerpt: the page's text, escaped, with <mark> round the match. */
		excerpt: string;
	}
	interface PagefindData {
		url: string;
		excerpt: string;
		meta: { title?: string };
		sub_results?: { url: string; title: string; excerpt: string }[];
	}
	interface Pagefind {
		debouncedSearch(
			query: string,
			options?: object,
			ms?: number,
		): Promise<{ results: { data(): Promise<PagefindData> }[] } | null>;
	}

	const HINT = 'Type a word: calibrate, servo, gphoto2…';

	let dialog: HTMLDialogElement;
	let input: HTMLInputElement;
	let list: HTMLUListElement;
	let query = $state('');
	let results: Result[] = $state([]);
	let status = $state(HINT);
	let pagefind: Promise<Pagefind> | undefined;

	export function open() {
		if (dialog.open) return;
		dialog.showModal();
		input.select();
		// A URL known only in the browser, so the build leaves it alone: the index is written
		// after the site is built.
		pagefind ??= import(/* @vite-ignore */ `${location.origin}/pagefind/pagefind.js`).catch(
			(error) => {
				status = 'Search works on the built site only (pnpm build, then pnpm preview).';
				throw error;
			},
		);
	}

	async function search() {
		const q = query.trim();
		if (!q) {
			results = [];
			status = HINT;
			return;
		}
		const found = await (await pagefind!).debouncedSearch(q, {}, 120);
		if (!found) return; // a newer query replaced this one
		const pages = await Promise.all(found.results.slice(0, 8).map((r) => r.data()));
		results = pages.map((r) => {
			const best = r.sub_results?.[0];
			return {
				url: best?.url ?? r.url,
				title:
					best && best.title !== r.meta.title
						? `${r.meta.title} › ${best.title}`
						: (r.meta.title ?? r.url),
				excerpt: best?.excerpt ?? r.excerpt,
			};
		});
		status = results.length
			? `${results.length} ${results.length === 1 ? 'page' : 'pages'} for “${q}”`
			: `Nothing found for “${q}”.`;
	}

	function shortcut(e: KeyboardEvent) {
		const typing =
			e.target instanceof HTMLElement && e.target.closest('input, textarea, [contenteditable]');
		if ((e.key === 'k' && (e.metaKey || e.ctrlKey)) || (e.key === '/' && !typing)) {
			e.preventDefault();
			open();
		}
	}

	// Arrow keys move between the field and the results; Enter follows a link as usual.
	function arrows(e: KeyboardEvent) {
		if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
		const items = [input, ...list.querySelectorAll('a')];
		const at = items.findIndex((el) => el === document.activeElement);
		const next =
			items[Math.min(items.length - 1, Math.max(0, at + (e.key === 'ArrowDown' ? 1 : -1)))];
		if (next) {
			e.preventDefault();
			next.focus();
		}
	}
</script>

<svelte:window onkeydown={shortcut} />

<!-- A click on the backdrop (the dialog itself, outside the panel) closes it. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog
	class="search"
	aria-label="Search the docs"
	bind:this={dialog}
	onclick={(e) => e.target === dialog && dialog.close()}
	onkeydown={arrows}
>
	<form method="dialog" class="panel" role="search">
		<div class="field">
			<svg viewBox="0 0 24 24" aria-hidden="true">
				<circle cx="11" cy="11" r="7"></circle>
				<path d="m20 20-3.5-3.5"></path>
			</svg>
			<label class="sr-only" for="search-input">Search the docs</label>
			<input
				id="search-input"
				type="search"
				placeholder="Search the docs"
				autocomplete="off"
				spellcheck="false"
				aria-controls="search-results"
				bind:this={input}
				bind:value={query}
				oninput={search}
			/>
			<button class="close" value="close" aria-label="Close search">
				<kbd>Esc</kbd>
				<span>Close</span>
			</button>
		</div>
		<p class="status" role="status">{status}</p>
		<ul class="results" id="search-results" bind:this={list}>
			{#each results as r (r.url)}
				<li>
					<a href={r.url} onclick={() => dialog.close()}>
						<strong>{r.title}</strong>
						<span>{@html r.excerpt}</span>
					</a>
				</li>
			{/each}
		</ul>
	</form>
</dialog>

<style>
	.search {
		width: min(36rem, calc(100vw - 2rem));
		max-height: min(32rem, calc(100dvh - 4rem));
		margin: 12vh auto auto;
		padding: 0;
		border: 1px solid var(--color-rule);
		border-radius: var(--radius-md);
		background: var(--color-paper-2);
		color: var(--color-ink-2);
		box-shadow: var(--shadow-raise);
	}
	.search::backdrop {
		background: var(--color-scrim);
	}
	.panel {
		display: flex;
		flex-direction: column;
		max-height: inherit;
	}
	.field {
		display: flex;
		align-items: center;
		gap: var(--space-xs);
		padding: var(--space-2xs) var(--space-sm);
		border-bottom: 1px solid var(--color-rule-2);
	}
	.field:has(input:focus-visible) {
		box-shadow: inset 0 -2px 0 var(--color-focus);
	}
	svg {
		width: 1.125rem;
		height: 1.125rem;
		flex: none;
		fill: none;
		stroke: var(--color-muted);
		stroke-width: 2;
		stroke-linecap: round;
	}
	input {
		flex: 1;
		min-width: 0;
		min-height: var(--control-h);
		border: 0;
		background: transparent;
		color: var(--color-ink);
		font: 400 var(--text-lg) / 1 var(--font-body);
	}
	/* The ring is the field's bottom line: an outline round a borderless input looks lost */
	input:focus-visible {
		outline: none;
	}
	input::-webkit-search-cancel-button {
		display: none;
	}
	.close {
		display: grid;
		place-items: center;
		flex: none;
		min-width: 2.5rem;
		min-height: 2rem;
		padding: 0 var(--space-2xs);
		border: 1px solid var(--color-rule-2);
		border-radius: var(--radius-sm);
		background: transparent;
		color: var(--color-muted);
		font: 500 var(--text-ui) / 1 var(--font-mono);
		cursor: pointer;
	}
	.close:hover {
		color: var(--color-ink);
	}
	.close kbd {
		all: unset;
	}
	.close span {
		display: none;
	}
	.status {
		padding: var(--space-xs) var(--space-sm) 0;
		color: var(--color-muted);
		font-size: var(--text-sm);
	}
	.results {
		list-style: none;
		margin: 0;
		padding: var(--space-2xs);
		overflow-y: auto;
	}
	.results a {
		display: grid;
		gap: var(--space-3xs);
		padding: var(--space-xs) var(--space-sm);
		border-radius: var(--radius-sm);
		text-decoration: none;
		color: var(--color-ink-2);
		font-size: var(--text-sm);
	}
	.results a:hover,
	.results a:focus-visible {
		background: var(--color-paper-3);
		outline-offset: -2px;
	}
	strong {
		color: var(--color-ink);
		font-weight: 600;
	}
	.results :global(mark) {
		background: var(--color-accent-bg);
		color: var(--color-link);
		border-radius: 3px;
	}
	/* Phones: the dialog fills the screen, so there is no backdrop to tap, and no Esc key */
	@media (max-width: 30rem) {
		.search {
			width: 100vw;
			max-width: none;
			max-height: 100dvh;
			height: 100dvh;
			margin: 0;
			border-radius: 0;
		}
		.close {
			min-width: var(--control-h);
			min-height: var(--control-h);
			border-color: transparent;
			color: var(--color-ink);
			font: 500 var(--text-md) / 1 var(--font-body);
		}
		.close kbd {
			display: none;
		}
		.close span {
			display: inline;
		}
	}
</style>
