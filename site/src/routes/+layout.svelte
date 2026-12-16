<script lang="ts">
	import '../styles/global.css';

	import { UMAMI } from '#lib/analytics.js';
	import Footer from '#lib/components/Footer.svelte';
	import Header from '#lib/components/Header.svelte';

	let { data, children } = $props();
</script>

<svelte:head>
	<script
		defer
		src={UMAMI.src}
		data-website-id={UMAMI.websiteId}
		data-domains={UMAMI.domains}
	></script>
</svelte:head>

<a class="skip" href="#main">Skip to content</a>
<div class="window">
	<Header />
	<main id="main">
		{@render children()}
	</main>
	<Footer version={data.version} />
</div>

<style>
	/* The footer stays at the bottom of a short page. */
	.window {
		display: grid;
		grid-template-rows: auto 1fr auto;
		min-height: 100dvh;
	}
	main {
		min-width: 0;
	}
	.skip {
		position: absolute;
		left: var(--space-sm);
		top: -4rem;
		z-index: 40;
		padding: var(--space-2xs) var(--space-sm);
		border-radius: var(--radius-sm);
		background: var(--color-accent);
		color: var(--color-accent-ink);
		font-weight: 600;
		text-decoration: none;
	}
	.skip:focus-visible {
		top: var(--space-2xs);
	}
</style>
