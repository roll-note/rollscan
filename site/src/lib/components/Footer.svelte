<script lang="ts">
	import { REPO_URL } from '#lib/docs-map.js';

	let { version }: { version: string } = $props();
</script>

<footer class="foot">
	<p>Rollscan {version}, MIT licensed</p>
	<nav aria-label="Project">
		<a href={REPO_URL}>Source</a>
		<a href={`${REPO_URL}/issues`}>Report a problem</a>
		<a href="https://roll-note.com">Rollnote</a>
		<a href="/privacy/">Privacy</a>
	</nav>
</footer>

<style>
	.foot {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 0 var(--space-md);
		padding: var(--space-2xs) var(--space-md);
		border-top: 1px solid var(--color-rule-2);
		background: var(--color-bar);
		color: var(--color-muted);
		font-size: var(--text-sm);
	}
	nav {
		display: flex;
		flex-wrap: wrap;
		gap: 0 var(--space-md);
	}
	a {
		display: inline-flex;
		align-items: center;
		min-height: var(--btn-h);
		color: var(--color-muted);
		text-decoration: none;
		white-space: nowrap;
	}
	a:hover {
		color: var(--color-ink);
	}
</style>
