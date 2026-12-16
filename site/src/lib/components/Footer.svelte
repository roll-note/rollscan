<script lang="ts">
	import { NAV, REPO_URL } from '#lib/docs-map.js';
	import Brand from './Brand.svelte';

	let { version }: { version: string } = $props();
</script>

<footer class="foot">
	<div class="top">
		<div class="who">
			<a href="/" class="brand" aria-label="Rollscan, home"><Brand /></a>
			<p>An open-source film scanner. Every frame, centered.</p>
		</div>
		<nav aria-label="Site, again">
			{#each NAV as l (l.href)}
				<a href={l.href}>{l.label}</a>
			{/each}
			<a href="/status/">Status</a>
			<a href="/privacy/">Privacy</a>
			<a href={REPO_URL}>Source</a>
			<a href={`${REPO_URL}/issues`}>Report a problem</a>
		</nav>
	</div>
	<div class="bottom">
		<p>Rollscan {version}, MIT licensed.</p>
		<p>
			The sibling of <a href="https://roll-note.com">rollnote</a>, the film photography notebook.
		</p>
	</div>
</footer>

<style>
	.foot {
		width: min(100% - 2 * var(--space-xl), var(--page-w));
		margin: 0 auto;
		padding-block: var(--space-xl) var(--space-lg);
		border-top: 1px solid var(--color-rule-2);
		color: var(--color-muted);
		font-size: var(--text-sm);
	}
	.top {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-lg);
		padding-bottom: var(--space-lg);
		border-bottom: 1px solid var(--color-rule-2);
	}
	.who {
		display: grid;
		gap: var(--space-2xs);
	}
	.brand {
		justify-self: start;
	}
	nav {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2xs) var(--space-md);
	}
	nav a {
		color: var(--color-ink-2);
		font-size: var(--text-md);
		text-decoration: none;
		white-space: nowrap;
	}
	nav a:hover {
		color: var(--color-ink);
	}
	.bottom {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		gap: var(--space-2xs) var(--space-md);
		padding-top: var(--space-md);
	}
	.bottom a {
		color: var(--color-ink-2);
	}
	@media (max-width: 40rem) {
		.foot {
			width: calc(100% - 2 * var(--space-sm));
		}
	}
</style>
