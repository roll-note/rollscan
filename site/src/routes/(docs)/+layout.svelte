<script lang="ts">
	// The docs and the pages beside them (parts, download, changelog, status): the docs menu on
	// the left, as the app has its panel, and the page beside it. On a narrow screen the menu
	// is in the bar's menu (Header.svelte).
	import { page } from '$app/state';

	let { data, children } = $props();
</script>

<div class="shell">
	<aside class="sidebar">
		<nav aria-label="Docs">
			{#each data.nav as g (g.group)}
				<section>
					{#if g.group}<h2>{g.group}</h2>{/if}
					<ul>
						{#each g.items as l (l.href)}
							<li>
								<a href={l.href} aria-current={page.url.pathname === l.href ? 'page' : undefined}>
									{l.label}
								</a>
							</li>
						{/each}
					</ul>
				</section>
			{/each}
		</nav>
	</aside>
	<div class="content">
		{@render children()}
	</div>
</div>

<style>
	.shell {
		display: grid;
		grid-template-columns: var(--sidebar-w) minmax(0, 1fr);
		height: 100%;
	}
	.sidebar {
		position: sticky;
		top: var(--nav-h);
		align-self: start;
		height: calc(100dvh - var(--nav-h));
		overflow-y: auto;
		padding: var(--space-md) var(--space-xs) var(--space-xl);
		border-right: 1px solid var(--color-rule-2);
	}
	section + section {
		margin-top: var(--space-md);
	}
	h2 {
		margin-bottom: var(--space-3xs);
		padding-inline: var(--space-xs);
		color: var(--color-ink);
		font-size: var(--text-xs);
		font-weight: 600;
		letter-spacing: 0;
	}
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	/* The app's list: the row you are on is tinted blue, with a blue edge. */
	a {
		display: flex;
		align-items: center;
		min-height: 2rem;
		padding: 0.25rem var(--space-xs);
		border-radius: var(--radius-sm);
		color: var(--color-ink-2);
		font-size: var(--text-sm);
		line-height: 1.35;
		text-decoration: none;
	}
	a:hover {
		background: var(--color-paper-3);
		color: var(--color-ink);
	}
	a[aria-current='page'] {
		background: var(--color-picked);
		box-shadow: inset 2px 0 0 var(--color-accent);
		color: var(--color-ink);
		font-weight: 500;
	}
	.content {
		min-width: 0;
	}
	@media (width < 48rem) {
		.shell {
			grid-template-columns: minmax(0, 1fr);
		}
		.sidebar {
			display: none;
		}
	}
</style>
