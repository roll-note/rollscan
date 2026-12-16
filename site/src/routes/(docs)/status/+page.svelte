<script lang="ts">
	import Article from '#lib/components/Article.svelte';
	import { REPO_URL } from '#lib/docs-map.js';

	let { data } = $props();

	const kind = (labels: string[]) => labels.find((l) => l.startsWith('Kind/'))?.slice(5) ?? 'Other';
	const priority = (labels: string[]) => labels.find((l) => l.startsWith('Priority/'))?.slice(9);
	/** What someone using the scanner looks for first comes first; a kind not listed goes last. */
	const order = ['Feature', 'Enhancement', 'Bug', 'Security', 'Documentation', 'Testing'];
	const rank = (k: string) => (order.includes(k) ? order.indexOf(k) : order.length);
	const kinds = $derived(
		[...new Set(data.issues.map((i) => kind(i.labels)))].sort(
			(a, b) => rank(a) - rank(b) || a.localeCompare(b),
		),
	);
	const kindName: Record<string, string> = {
		Feature: 'Features',
		Enhancement: 'Improvements',
		Bug: 'Bugs',
	};
	const proofLabel = {
		proven: 'Proven',
		partial: 'Partly proven',
		unproven: 'Not proven yet',
	};
</script>

<Article
	title="Status and roadmap"
	description="What has been run on the real Rollscan scanner and what has not, and the open issues: what is planned or known to be missing."
	wide
>
	{#snippet lede()}
		<p>
			Rollscan is a working prototype: this page shows what has run on the real scanner and what is
			planned.
		</p>
	{/snippet}

	<h2 id="status">What has been proven</h2>
	<ul class="rows">
		{#each data.rows as r (r.part)}
			<li>
				<span class="proof proof--{r.proof}">{proofLabel[r.proof]}</span>
				<span class="part">{r.part}</span>
				<span class="detail">{r.status}</span>
			</li>
		{/each}
	</ul>

	<h2 id="roadmap">Roadmap</h2>
	<p class="intro">
		The open issues on Forgejo. Comment on one that matters to you, or
		<a href={`${REPO_URL}/issues/new`}>open a new one</a>.
	</p>
	{#each kinds as k (k)}
		<h3>{kindName[k] ?? k}</h3>
		<ul class="issues">
			{#each data.issues.filter((i) => kind(i.labels) === k) as i (i.number)}
				<li>
					<a href={i.url}>
						<span class="num">#{i.number}</span>
						<span class="title">{i.title}</span>
						{#if priority(i.labels)}<span class="prio">{priority(i.labels)} priority</span>{/if}
					</a>
				</li>
			{/each}
		</ul>
	{/each}
</Article>

<style>
	h2 {
		margin-top: var(--space-xl);
		font-size: var(--text-xl);
	}
	h3 {
		margin-top: var(--space-lg);
		font-size: var(--text-md);
	}
	.intro {
		margin-top: var(--space-xs);
	}
	ul {
		margin: var(--space-sm) 0 0;
		padding: 0;
		list-style: none;
		border-top: 1px solid var(--color-rule-2);
	}
	li {
		border-bottom: 1px solid var(--color-rule-2);
	}
	/* The app's inspector rows: the state on the left, what it is about on the right. */
	.rows li {
		display: grid;
		grid-template-columns: 9.5rem minmax(0, 1fr);
		gap: var(--space-3xs) var(--space-md);
		padding: var(--space-xs) 0;
		font-size: var(--text-sm);
	}
	.rows .proof {
		grid-row: span 2;
	}
	.part {
		color: var(--color-ink);
		font-weight: 500;
	}
	.detail {
		grid-column: 2;
		color: var(--color-muted);
	}
	.issues a {
		display: grid;
		grid-template-columns: 2.75em minmax(0, 1fr) auto;
		align-items: baseline;
		gap: var(--space-3xs) var(--space-sm);
		min-height: var(--btn-h);
		padding: var(--space-xs) var(--space-2xs);
		color: var(--color-ink);
		text-decoration: none;
	}
	.issues a:hover {
		background: var(--color-paper-3);
	}
	.issues a:hover .title {
		text-decoration: underline;
	}
	.issues a:focus-visible {
		outline-offset: -2px;
	}
	.num,
	.prio {
		color: var(--color-muted);
		font-size: var(--text-sm);
		font-variant-numeric: tabular-nums;
	}
	@media (width < 30rem) {
		.rows li {
			grid-template-columns: minmax(0, 1fr);
		}
		.rows .proof {
			grid-row: auto;
		}
		.detail {
			grid-column: 1;
		}
		.issues a {
			grid-template-columns: 2.75em minmax(0, 1fr);
		}
		.prio {
			grid-column: 2;
		}
	}
</style>
