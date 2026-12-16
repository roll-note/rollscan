<script lang="ts">
	// The bar on top of every page, laid out as roll-note.com's: the lockup, the site's places in
	// the middle, the search, the source and the download on the right. On a narrow screen the
	// places, and the docs menu on the pages that have one, go in a menu.
	import { afterNavigate } from '$app/navigation';
	import { page } from '$app/state';
	import { NAV, REPO_URL } from '#lib/docs-map.js';
	import Brand from './Brand.svelte';
	import ForgejoIcon from './ForgejoIcon.svelte';
	import Search from './Search.svelte';

	let search: Search;
	let menuOpen = $state(false);
	let scrolled = $state(false);
	const here = (href: string) => (page.url.pathname.startsWith(href) ? 'page' : undefined);

	afterNavigate(() => (menuOpen = false));
</script>

<svelte:window
	onkeydown={(e) => e.key === 'Escape' && (menuOpen = false)}
	onscroll={() => (scrolled = scrollY > 8)}
/>

<header class="bar" class:scrolled>
	<a href="/" class="brand" aria-label="Rollscan, home"><Brand /></a>

	<nav class="places" aria-label="Site">
		{#each NAV.filter((l) => l.href !== '/download/') as l (l.href)}
			<a href={l.href} aria-current={here(l.href)}>{l.label}</a>
		{/each}
	</nav>

	<div class="end">
		<button
			class="round search"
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
		<a class="round source" href={REPO_URL} aria-label="Source code on Forgejo" title="Source code">
			<ForgejoIcon />
		</a>
		<a class="btn btn--primary btn--sm download" href="/download/">Download</a>
		<button
			class="round menu-button"
			type="button"
			aria-expanded={menuOpen}
			aria-controls="menu"
			onclick={() => (menuOpen = !menuOpen)}
		>
			<svg viewBox="0 0 24 24" aria-hidden="true">
				{#if menuOpen}
					<path d="M6 6l12 12M18 6 6 18"></path>
				{:else}
					<path d="M4 8h16M4 16h16"></path>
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
		display: grid;
		grid-template-columns: 1fr auto 1fr;
		align-items: center;
		gap: var(--space-lg);
		height: var(--nav-h);
		padding: 0 var(--space-xl);
		border-bottom: 1px solid transparent;
		background: var(--color-page);
		transition:
			border-color var(--dur-mid) var(--ease-out),
			background-color var(--dur-mid) var(--ease-out);
	}
	/* Once the page moves under it, the bar lets it show through, behind a hairline. */
	.bar.scrolled {
		border-bottom-color: var(--color-rule-2);
		background: var(--color-bar);
		backdrop-filter: blur(14px);
	}
	.brand {
		display: flex;
		align-items: center;
		justify-self: start;
		text-decoration: none;
	}
	.places {
		display: flex;
		gap: var(--space-xl);
	}
	.places a {
		color: var(--color-muted);
		font-size: var(--text-md);
		text-decoration: none;
		white-space: nowrap;
		transition: color var(--dur-short) var(--ease-out);
	}
	.places a:hover,
	.places a[aria-current='page'] {
		color: var(--color-ink);
	}
	.end {
		display: flex;
		align-items: center;
		justify-self: end;
		gap: var(--space-2xs);
	}
	.round {
		display: grid;
		place-items: center;
		width: var(--btn-h);
		height: var(--btn-h);
		border: 1px solid var(--color-rule-2);
		border-radius: 50%;
		background: transparent;
		color: var(--color-ink-2);
		cursor: pointer;
		transition:
			border-color var(--dur-short) var(--ease-out),
			color var(--dur-short) var(--ease-out);
	}
	.round:hover {
		border-color: var(--color-rule);
		color: var(--color-ink);
	}
	.download {
		margin-inline-start: var(--space-2xs);
	}
	/* On a wide screen the search is a field, as on the docs of most tools; narrower, its icon. */
	.search__text,
	.search kbd {
		display: none;
	}
	@media (width >= 80rem) {
		.search {
			display: flex;
			justify-content: flex-start;
			gap: var(--space-2xs);
			width: 16rem;
			padding: 0 var(--space-2xs) 0 var(--space-sm);
			border-radius: var(--radius-pill);
			background: var(--color-paper-2);
			color: var(--color-muted);
			font: 400 var(--text-sm) / 1 var(--font-body);
			cursor: text;
		}
		.search:hover {
			color: var(--color-ink-2);
		}
		.search__text {
			display: inline;
			flex: 1;
			text-align: start;
		}
		.search kbd {
			display: inline;
			padding: 0.25rem 0.5rem;
			border: 1px solid var(--color-rule-2);
			border-radius: var(--radius-pill);
			font: 500 var(--text-ui-sm) / 1 var(--font-mono);
		}
	}
	svg {
		width: 1.125rem;
		height: 1.125rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
	}
	.menu-button {
		display: none;
	}
	.menu-button[aria-expanded='true'] {
		border-color: var(--color-rule);
		color: var(--color-ink);
	}

	/* The menu on narrow screens: below the bar, the whole width, scrolled on its own. */
	.menu {
		position: fixed;
		inset: var(--nav-h) 0 0;
		z-index: 19;
		overflow-y: auto;
		padding: var(--space-md) var(--space-md) var(--space-xl);
		background: var(--color-page);
	}
	.menu ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.menu__site {
		padding-bottom: var(--space-md);
		border-bottom: 1px solid var(--color-rule-2);
	}
	.menu__site a {
		font-size: var(--text-xl);
		font-weight: 600;
		letter-spacing: -0.02em;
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

	@media (width < 64rem) {
		.bar {
			padding: 0 var(--space-md);
		}
		.places {
			gap: var(--space-md);
		}
	}
	@media (width < 52rem) {
		.bar {
			grid-template-columns: 1fr auto;
			padding: 0 var(--space-sm);
		}
		.places,
		.source,
		.download {
			display: none;
		}
		.menu-button {
			display: grid;
		}
	}
	@media (width >= 52rem) {
		.menu {
			display: none;
		}
	}
</style>
