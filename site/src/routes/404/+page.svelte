<script lang="ts">
	import Meta from '#lib/components/Meta.svelte';
</script>

<Meta title="Page not found" description="This page does not exist on the Rollscan website." />

<section class="wrap">
	<h1>Page not found</h1>
	<p>This page does not exist, or it has moved.</p>
	<p class="actions">
		<a class="btn btn--primary" href="/">Home page</a>
		<a class="btn" href="/docs/">Documentation</a>
	</p>
</section>

<style>
	section {
		padding-block: var(--space-3xl);
	}
	h1 {
		font-size: var(--text-3xl);
	}
	p {
		margin-top: var(--space-sm);
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-xs);
		margin-top: var(--space-lg);
	}
</style>
