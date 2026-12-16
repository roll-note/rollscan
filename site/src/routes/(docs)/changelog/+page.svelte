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
	toc={data.releases.map((r) => ({ depth: 2, id: r.tag, text: r.tag }))}
>
	{#snippet lede()}
		<p>
			Each release, newest first: one with a <strong>Breaking</strong> part asks you to do something before
			you scan again.
		</p>
	{/snippet}

	{#each data.releases as r (r.tag)}
		<section class="release" aria-labelledby={r.tag}>
			<h2 id={r.tag}>
				{r.tag}
				{#if r.prerelease}<span class="tag">Pre-release</span>{/if}
				<span class="date">{day(r.date)}</span>
			</h2>
			{#if r.html.trim()}
				<div class="prose">{@html r.html}</div>
			{:else}
				<p class="empty">No notes were written for this release.</p>
			{/if}
			{#if r.assets.length}
				<ul class="files">
					{#each r.assets as a (a.url)}
						<li>
							<a class="btn" href={a.url} download={a.name} title={a.name}>
								Download {kind(a.name)}, {fileSize(a.size)}
							</a>
						</li>
					{/each}
				</ul>
			{/if}
		</section>
	{/each}
</Article>

<style>
	.release {
		padding-top: var(--space-lg);
		border-top: 1px solid var(--color-rule-2);
	}
	.release + .release {
		margin-top: var(--space-xl);
	}
	h2 {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: var(--space-3xs) var(--space-sm);
		margin-bottom: var(--space-sm);
		font-size: var(--text-xl);
	}
	.date {
		color: var(--color-muted);
		font-size: var(--text-sm);
		font-weight: 400;
		letter-spacing: 0;
	}
	.tag {
		padding: 0.15rem 0.45rem;
		border: 1px solid var(--color-rule);
		border-radius: 4px;
		color: var(--color-muted);
		font-size: var(--text-ui);
		font-weight: 500;
		letter-spacing: 0;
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
</style>
