<script lang="ts">
	// The bar on top of every page, the app's title bar: the lockup, the site's places as the
	// app's tabs, the search and the source. On a narrow screen the places, and the docs menu
	// on the pages that have one, go in a menu.
	import { afterNavigate } from '$app/navigation';
	import { page } from '$app/state';
	import { NAV, REPO_URL } from '#lib/docs-map.js';
	import Brand from './Brand.svelte';
	import ForgejoIcon from './ForgejoIcon.svelte';
	import Search from './Search.svelte';

	let search: Search;
	let menuOpen = $state(false);
	const here = (href: string) => (page.url.pathname.startsWith(href) ? 'page' : undefined);

	afterNavigate(() => (menuOpen = false));
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && (menuOpen = false)} />

<header class="bar">
	<a href="/" class="brand" aria-label="Rollscan, home"><Brand /></a>

	<nav class="tabs" aria-label="Site">
		{#each NAV as l (l.href)}
			<a href={l.href} aria-current={here(l.href)}>{l.label}</a>
		{/each}
	</nav>

	<div class="end">
		<button
			class="search"
			type="button"
			aria-label="Search the docs"
			aria-keyshortcuts="Control+K /"
			onclick={() => search.open()}
		>
			<svg viewBox="0 0 24 24" aria-hidden="true">
				<circle cx="11" cy="11" r="7"></circle>
				<path d="m20 20-3.5-3.5"></path>
			</svg>
			<span class="search__text">Search the docs</span>
			<kbd>Ctrl K</kbd>
		</button>
		<a class="source" href={REPO_URL} aria-label="Source code on Forgejo">
			<ForgejoIcon />
			<span>Source</span>
		</a>
		<button
			class="menu-button"
			type="button"
			aria-expanded={menuOpen}
			aria-controls="menu"
			onclick={() => (menuOpen = !menuOpen)}
		>
			<svg viewBox="0 0 24 24" aria-hidden="true">
				{#if menuOpen}
					<path d="M6 6l12 12M18 6 6 18"></path>
				{:else}
					<path d="M4 7h16M4 12h16M4 17h16"></path>
				{/if}
			</svg>
			<span class="sr-only">Menu</span>
		</button>
	</div>
</header>

{#if menuOpen}
	<nav class="menu" id="menu" aria-label="Menu">
		<ul class="menu__site">
			{#each NAV as l (l.href)}
				<li><a href={l.href} aria-current={here(l.href)}>{l.label}</a></li>
			{/each}
			<li><a href={REPO_URL}>Source on Forgejo</a></li>
		</ul>
		{#each page.data.nav ?? [] as g (g.group)}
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
{/if}

<Search bind:this={search} />

<style>
	.bar {
		position: sticky;
		top: 0;
		z-index: 20;
		display: flex;
		align-items: stretch;
		gap: var(--space-lg);
		height: var(--nav-h);
		padding: 0 var(--space-md);
		border-bottom: 1px solid var(--color-rule-2);
		background: var(--color-bar);
	}
	.brand {
		display: flex;
		align-items: center;
		flex: none;
		text-decoration: none;
	}
	/* The app's tabs ("Scan", "Convert"): the one you are on is underlined in blue. */
	.tabs {
		display: flex;
		gap: var(--space-md);
	}
	.tabs a {
		display: flex;
		align-items: center;
		color: var(--color-muted);
		font-size: var(--text-sm);
		font-weight: 500;
		text-decoration: none;
		white-space: nowrap;
		box-shadow: inset 0 -2px 0 transparent;
		transition:
			color var(--dur-short) var(--ease-out),
			box-shadow var(--dur-short) var(--ease-out);
	}
	.tabs a:hover {
		color: var(--color-ink);
	}
	.tabs a[aria-current='page'] {
		color: var(--color-ink);
		box-shadow: inset 0 -2px 0 var(--color-accent);
	}
	.end {
		display: flex;
		align-items: center;
		gap: var(--space-sm);
		margin-inline-start: auto;
	}
	.search {
		display: flex;
		align-items: center;
		gap: var(--space-2xs);
		width: 15rem;
		height: 2.25rem;
		padding: 0 var(--space-2xs) 0 var(--space-xs);
		border: 1px solid var(--color-rule-2);
		border-radius: var(--radius-sm);
		background: var(--color-paper-2);
		color: var(--color-muted);
		font: 400 var(--text-sm) / 1 var(--font-body);
		cursor: pointer;
	}
	.search:hover {
		border-color: var(--color-rule);
		color: var(--color-ink-2);
	}
	svg {
		width: 1.125rem;
		height: 1.125rem;
		flex: none;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
	}
	.search__text {
		flex: 1;
		text-align: start;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	kbd {
		padding: 0.2rem 0.35rem;
		border: 1px solid var(--color-rule-2);
		border-radius: 4px;
		font: 500 var(--text-ui-sm) / 1 var(--font-mono);
		white-space: nowrap;
	}
	.source {
		display: inline-flex;
		align-items: center;
		gap: var(--space-2xs);
		min-height: var(--btn-h);
		color: var(--color-muted);
		font-size: var(--text-sm);
		font-weight: 500;
		text-decoration: none;
	}
	.source:hover {
		color: var(--color-ink);
	}
	.menu-button {
		display: none;
		place-items: center;
		width: var(--control-h);
		height: var(--control-h);
		border: 0;
		border-radius: var(--radius-sm);
		background: transparent;
		color: var(--color-ink);
		cursor: pointer;
	}
	.menu-button[aria-expanded='true'] {
		background: var(--color-paper-3);
	}

	/* The menu on narrow screens: below the bar, the whole width, scrolled on its own. */
	.menu {
		position: fixed;
		inset: var(--nav-h) 0 0;
		z-index: 19;
		overflow-y: auto;
		padding: var(--space-sm) var(--space-md) var(--space-xl);
		background: var(--color-page);
	}
	.menu ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.menu__site {
		padding-bottom: var(--space-sm);
		border-bottom: 1px solid var(--color-rule-2);
	}
	.menu__site a {
		font-size: var(--text-lg);
		font-weight: 600;
	}
	.menu section {
		margin-top: var(--space-md);
	}
	.menu h2 {
		color: var(--color-muted);
		font-size: var(--text-sm);
		font-weight: 500;
		letter-spacing: 0;
	}
	.menu a {
		display: flex;
		align-items: center;
		min-height: var(--control-h);
		color: var(--color-ink-2);
		text-decoration: none;
	}
	.menu a[aria-current='page'] {
		color: var(--color-link);
	}

	/* Below 64rem the search shrinks to its icon; below 48rem the places go in the menu. */
	@media (width < 64rem) {
		.search {
			width: var(--control-h);
			height: var(--control-h);
			justify-content: center;
			padding: 0;
			border-color: transparent;
			background: transparent;
			color: var(--color-ink);
		}
		.search__text,
		kbd {
			display: none;
		}
	}
	@media (width < 48rem) {
		.bar {
			padding: 0 var(--space-2xs) 0 var(--space-sm);
		}
		.tabs,
		.source {
			display: none;
		}
		.menu-button {
			display: grid;
		}
		.end {
			gap: 0;
		}
	}
	@media (width >= 48rem) {
		.menu {
			display: none;
		}
	}
</style>
