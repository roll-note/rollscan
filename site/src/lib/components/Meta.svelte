<script lang="ts">
	// A page's title, description and link previews.
	import { page } from '$app/state';
	import { SITE_URL } from '#lib/docs-map.js';

	let { title, description }: { title: string; description: string } = $props();
	const full = $derived(page.url.pathname === '/' ? title : `${title} | Rollscan`);
	const canonical = $derived(`${SITE_URL}${page.url.pathname}`);
</script>

<svelte:head>
	<title>{full}</title>
	<meta name="description" content={description} />
	<link rel="canonical" href={canonical} />
	<meta property="og:type" content="website" />
	<meta property="og:site_name" content="Rollscan" />
	<meta property="og:title" content={full} />
	<meta property="og:description" content={description} />
	<meta property="og:url" content={canonical} />
	<meta property="og:image" content={`${SITE_URL}/og.png`} />
	<meta name="twitter:card" content="summary_large_image" />
</svelte:head>
