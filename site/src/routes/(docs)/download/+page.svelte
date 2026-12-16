<script lang="ts">
	import { track } from '#lib/analytics.js';
	import Article from '#lib/components/Article.svelte';
	import { copyButtons } from '#lib/copy.js';

	let { data } = $props();

	const date = $derived(
		data.latest.date.toLocaleDateString('en-GB', {
			day: 'numeric',
			month: 'long',
			year: 'numeric',
		}),
	);
	// Umami counts a copied command, with the system it is for (`source` for the build).
	const counted = (system: string) => () => track('copy-command', { system });
</script>

<Article
	title="Download"
	description={`Rollscan ${data.latest.tag} for Debian, Ubuntu, other Linux and Windows, and how to build it yourself.`}
	wide
>
	{#snippet lede()}
		<p>
			<strong>{data.latest.tag}</strong>, released {date}. <a href="/changelog/">What changed</a>
		</p>
	{/snippet}

	<div class="systems">
		{#each data.systems as s (s.id)}
			<section class="system" aria-labelledby={s.id}>
				<h2 id={s.id}>{s.name}</h2>
				{#if s.status.text}
					<p class="proof proof--{s.status.proof}">{s.status.text}</p>
				{/if}
				<p class="note">{s.note}</p>
				<div class="action">
					<a
						class="btn"
						class:btn--primary={s.action.primary}
						href={s.action.href}
						download={s.action.file?.name}
						data-umami-event={s.action.file ? 'download' : 'build-from-source'}
						data-umami-event-system={s.id}
						data-umami-event-file={s.action.file?.name}
					>
						{s.action.label}
					</a>
					{#if s.command}
						<p class="or">Or all of it in one command:</p>
						<div {@attach copyButtons(s.command, counted(s.id))}>{@html s.command}</div>
					{/if}
				</div>
				<p class="links"><a href={s.docs}>Install step by step</a></p>
			</section>
		{/each}
	</div>

	<p class="measure">
		<a href="/docs/build-guide/#flash-the-arduino">Flashing the Arduino</a> also needs arduino-cli or
		the Arduino IDE.
	</p>

	<h2 id="source">From source</h2>
	<p class="measure">
		You need Rust and, on Linux, the libraries the window is drawn with:
		<a href="/docs/installing-in-depth/#building-it-yourself">building it yourself</a>.
	</p>
	<div class="block" {@attach copyButtons(data.source, counted('source'))}>{@html data.source}</div>

	<h2 id="older">Older versions</h2>
	<ul class="older links">
		{#each data.older as r (r.tag)}
			<li><a href={r.url}>{r.tag}</a></li>
		{/each}
	</ul>
</Article>

<style>
	.measure {
		max-width: var(--measure);
	}
	h2 {
		margin-top: var(--space-xl);
		font-size: var(--text-xl);
	}
	.measure,
	.block {
		margin-top: var(--space-sm);
	}
	/* One column per system, side by side, divided by hairlines as the app's panels are. Each
	 * spans the same rows, so names, notes, buttons and links line up. */
	.systems {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		border-top: 1px solid var(--color-rule-2);
		border-left: 1px solid var(--color-rule-2);
	}
	.system {
		display: grid;
		grid-row: span 5;
		grid-template-rows: subgrid;
		grid-template-columns: minmax(0, 1fr);
		row-gap: var(--space-xs);
		min-width: 0;
		padding: var(--space-lg);
		border-right: 1px solid var(--color-rule-2);
		border-bottom: 1px solid var(--color-rule-2);
		font-size: var(--text-sm);
	}
	@media (width < 48rem) {
		.systems {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	.system h2 {
		margin: 0;
		font-size: var(--text-xl);
		letter-spacing: -0.025em;
	}
	.system .proof {
		align-items: flex-start;
		color: var(--color-ink-2);
		font-weight: 400;
	}
	.system .proof::before {
		align-self: flex-start;
		margin-top: 0.3em;
	}
	.proof--proven::before {
		color: var(--color-ok);
	}
	.proof--partial::before {
		color: var(--color-warn);
	}
	.proof--unproven::before {
		color: var(--color-muted);
	}
	.note,
	.or {
		color: var(--color-muted);
	}
	/* One column that can shrink: a long command scrolls inside its block instead of
	 * widening the column past the cell's padding. */
	.action {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: var(--space-xs);
		align-content: start;
		min-width: 0;
	}
	.action .btn {
		width: 100%;
	}
	/* The one command wraps, so all of it shows in the narrow column. */
	.action :global(pre.shiki) {
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.system .links {
		align-self: end;
	}
	.older {
		margin: var(--space-xs) 0 0;
		padding: 0;
		list-style: none;
	}
</style>
