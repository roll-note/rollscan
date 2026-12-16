<script lang="ts">
	import Article from '#lib/components/Article.svelte';
	import { fileSize } from '#lib/format.js';

	let { data } = $props();

	const day = (d: Date) =>
		d.toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric' });
	/** ".deb" rather than the whole file name, which is the same apart from it. */
	const kind = (name: string) =>
		/\.AppImage$/.test(name)
			? 'AppImage'
			: /-setup\.exe$/.test(name)
				? '.exe'
				: /^rollscan_/i.test(name)
					? (name.match(/\.[a-z]+$/)?.[0] ?? name)
					: name;
</script>

<Article
	title="Changelog"
	description="What changed in each release of Rollscan, written for people who built a scanner."
	wide
>
	{#snippet lede()}
		<p>
			Each release, newest first. One with a <strong>Breaking</strong> part asks you to do something before
			you scan again.
		</p>
	{/snippet}

	<ol class="releases">
		{#each data.releases as r (r.tag)}
			<li class="release" aria-labelledby={r.tag}>
				<header>
					<h2 id={r.tag}>{r.tag}</h2>
					<p class="date">{day(r.date)}</p>
					{#if r.prerelease}<p class="tag">Pre-release</p>{/if}
				</header>
				<div>
					{#if r.html.trim()}
						<div class="prose">{@html r.html}</div>
					{:else}
						<p class="empty">No notes were written for this release.</p>
					{/if}
					{#if r.assets.length}
						<ul class="files">
							{#each r.assets as a (a.url)}
								<li>
									<a class="btn btn--sm" href={a.url} download={a.name} title={a.name}>
										Download {kind(a.name)}, {fileSize(a.size)}
									</a>
								</li>
							{/each}
						</ul>
					{/if}
				</div>
			</li>
		{/each}
	</ol>
</Article>

<style>
	/* One row per release: its number and date on the left, kept in sight while its notes
	 * scroll past, as roll-note.com sets its numbered rows. */
	.releases {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.release {
		display: grid;
		grid-template-columns: minmax(0, 4fr) minmax(0, 8fr);
		gap: var(--space-xl);
		padding-block: var(--space-xl);
		border-bottom: 1px solid var(--color-rule-2);
	}
	/* The page's title already ends on a rule. */
	.release:first-child {
		padding-top: 0;
	}
	header {
		position: sticky;
		top: calc(var(--nav-h) + var(--space-md));
		align-self: start;
		display: grid;
		justify-items: start;
		gap: var(--space-2xs);
	}
	h2 {
		color: var(--color-accent-hi);
		font-size: clamp(2rem, 3vw, 2.75rem);
		font-weight: 500;
		letter-spacing: -0.04em;
		line-height: 1;
		font-variant-numeric: tabular-nums;
	}
	.date {
		color: var(--color-muted);
	}
	.tag {
		padding: 0.15rem 0.6rem;
		border: 1px solid var(--color-rule);
		border-radius: var(--radius-pill);
		color: var(--color-muted);
		font-size: var(--text-xs);
	}
	.prose {
		max-width: var(--measure);
	}
	.prose > :global(p:first-child) {
		color: var(--color-ink);
		font-size: var(--text-lg);
		line-height: 1.55;
	}
	/* The notes' own "New" and "Fixed": a step below the release, without the hairline. */
	.prose :global(h3) {
		margin-top: var(--space-md);
		padding-top: 0;
		border-top: 0;
		font-size: var(--text-md);
	}
	.empty {
		color: var(--color-muted);
	}
	.files {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-xs);
		margin: var(--space-md) 0 0;
		padding: 0;
		list-style: none;
	}
	@media (width < 48rem) {
		.release {
			grid-template-columns: minmax(0, 1fr);
			gap: var(--space-sm);
		}
		header {
			position: static;
		}
	}
</style>
