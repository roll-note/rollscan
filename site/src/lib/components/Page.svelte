<script lang="ts">
	// A page outside the docs menu (privacy): its title as large as the home page's
	// statements, then the page, the whole width. The pages listed in the docs menu use
	// Article.svelte, so the menu stays beside them.
	import type { Snippet } from 'svelte';

	import Meta from './Meta.svelte';

	interface Props {
		title: string;
		description: string;
		/** Under the title. */
		lede?: Snippet;
		children: Snippet;
	}
	let { title, description, lede, children }: Props = $props();
</script>

<Meta {title} {description} />

<div class="page" data-pagefind-body>
	<header class="wrap">
		<h1>{title}</h1>
		{#if lede}<div class="lede">{@render lede()}</div>{/if}
	</header>
	<div class="wrap">
		{@render children()}
	</div>
</div>

<style>
	.page {
		padding-bottom: var(--space-4xl);
	}
	header {
		display: grid;
		grid-template-columns: minmax(0, 7fr) minmax(0, 5fr);
		align-items: end;
		gap: var(--space-xl);
		padding-block: var(--space-3xl) var(--space-2xl);
	}
	h1 {
		font-size: var(--text-statement);
		font-weight: 650;
		letter-spacing: -0.045em;
		line-height: 0.98;
	}
	.lede {
		color: var(--color-ink-2);
		font-size: var(--text-lg);
		line-height: 1.55;
	}
	.lede :global(p + p) {
		margin-top: var(--space-xs);
	}
	@media (width < 64rem) {
		header {
			grid-template-columns: minmax(0, 1fr);
			gap: var(--space-md);
			padding-block: var(--space-2xl) var(--space-xl);
		}
	}
</style>
