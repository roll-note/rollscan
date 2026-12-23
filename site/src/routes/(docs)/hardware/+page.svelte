<script lang="ts">
	import { onMount } from 'svelte';

	import Article from '#lib/components/Article.svelte';
	import ModelStage from '#lib/components/ModelStage.svelte';
	import { REPO_URL } from '#lib/docs-map.js';

	let { data } = $props();

	type Part = (typeof data.kits)[number]['parts'][number];

	const all = $derived(data.kits.flatMap((k) => k.parts));
	let picked: Part | undefined = $state();
	const part = $derived(picked ?? all[0]);
	let phase: 'idle' | 'loading' | 'ready' | 'error' = $state('idle');

	let box: HTMLElement;
	let view: HTMLElement;
	let viewer: Promise<import('#lib/viewer.js').Viewer> | undefined;
	const load = () =>
		(viewer ??= import('#lib/viewer.js').then(({ createViewer }) => createViewer(view)));

	async function show(p: Part) {
		picked = p;
		phase = 'loading';
		try {
			if (await (await load()).show(p.stl, p.colour)) phase = 'ready';
		} catch {
			phase = 'error';
		}
	}

	// A click on a part shows it in the viewer; its link still downloads the STL when
	// JavaScript is off, or with a modifier or middle click.
	function choose(e: MouseEvent, p: Part) {
		if (e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
		e.preventDefault();
		show(p);
		// On narrow screens the viewer sits above the list: bring it back into view.
		box.scrollIntoView({
			behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth',
			block: 'nearest',
		});
	}

	onMount(() => {
		const start = new IntersectionObserver(
			([entry]) => {
				if (!entry.isIntersecting) return;
				start.disconnect();
				show(part);
			},
			{ rootMargin: '200px' },
		);
		start.observe(box);
		return () => {
			start.disconnect();
			// a viewer that never loaded has nothing to free
			viewer?.then(
				(v) => v.dispose(),
				() => {},
			);
		};
	});
</script>

<Article
	title="Parts in 3D"
	description="Every printed part of the Rollscan film scanner in 3D, with its STL and STEP files, and the assembled scanner for 35mm and 120."
	wide
>
	{#snippet lede()}
		<p>
			The scanner is one base plus a kit for your film, 35mm or 120. Every part comes from one
			CadQuery script,
			<a href={`${REPO_URL}/src/branch/main/hardware/cad/film_scanner_parts.py`}>
				film_scanner_parts.py
			</a>; print settings are in <a href="/docs/printed-parts/">Printed parts</a>.
		</p>
	{/snippet}

	<h2 id="assembled">The scanner assembled</h2>
	<ModelStage fallback={data.assembly} wide />

	<h2 id="parts">What to print</h2>
	<p class="measure">
		Print the base, then the kit for your film. Pick a part to see it in 3D and download it.
	</p>

	<div class="parts" data-state={phase}>
		<div class="picker">
			{#each data.kits as k (k.kit)}
				<section aria-labelledby={`kit-${k.kit}`}>
					<header>
						<h3 id={`kit-${k.kit}`}>{k.title}</h3>
						<span class="proof proof--proven">{k.proof}</span>
					</header>
					{#if k.note}<p class="note">{k.note}</p>{/if}
					<ul>
						{#each k.parts as p (p.file)}
							<li>
								<a
									class="part"
									href={p.stl}
									download
									aria-current={p === part ? 'true' : undefined}
									onclick={(e) => choose(e, p)}
								>
									<img
										src={p.render.src}
										srcset={p.render.srcset}
										sizes="5rem"
										width={p.render.width}
										height={p.render.height}
										alt=""
										loading="lazy"
									/>
									<span class="name">{p.name}</span>
									<span class="qty">{p.quantity}</span>
								</a>
							</li>
						{/each}
					</ul>
				</section>
			{/each}
			<p class="links">
				<a href={`${REPO_URL}/src/branch/main/hardware/stl`}>All STL files on Forgejo</a>
			</p>
		</div>

		<div class="viewer" bind:this={box}>
			<div class="view" bind:this={view}>
				<canvas
					aria-label="The picked part in 3D. Drag to turn it, Ctrl and scroll or pinch to zoom."
				></canvas>
				<p class="state">
					{phase === 'error' ? 'This part could not be shown in 3D.' : 'Loading the part…'}
				</p>
			</div>
			<div class="info" aria-live="polite">
				<h3>{part.name}</h3>
				<p class="meta">{part.kitTitle}, {part.quantity.toLowerCase()}</p>
				{#if part.notes}<p>{part.notes}</p>{/if}
				<p class="downloads">
					<a class="btn btn--primary" href={part.stl} download>Download STL</a>
					<a class="btn" href={part.step}>STEP</a>
				</p>
				<p class="hint">
					<code>{part.file}.stl</code> is already in print orientation.
					<span class="mouse">Drag to turn, Ctrl + scroll to zoom.</span>
					<span class="touch">Drag sideways to turn, pinch to zoom.</span>
				</p>
			</div>
		</div>
	</div>
</Article>

<style>
	h2 {
		margin: var(--space-xl) 0 var(--space-sm);
		font-size: var(--text-xl);
	}
	h2:first-of-type {
		margin-top: 0;
	}
	.measure {
		max-width: var(--measure);
	}
	.parts {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1.35fr);
		align-items: start;
		gap: var(--space-lg);
		margin-top: var(--space-md);
	}

	/* ------------------------------------------------------------ the picker */
	.picker {
		display: grid;
		gap: var(--space-lg);
	}
	header {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		justify-content: space-between;
		gap: var(--space-3xs) var(--space-sm);
		padding-bottom: var(--space-2xs);
		border-bottom: 1px solid var(--color-rule-2);
	}
	h3 {
		font-size: var(--text-md);
	}
	header .proof {
		font-size: var(--text-xs);
	}
	.note {
		margin-top: var(--space-2xs);
		color: var(--color-muted);
		font-size: var(--text-sm);
	}
	ul {
		display: grid;
		gap: 2px;
		margin: var(--space-2xs) 0 0;
		padding: 0;
		list-style: none;
	}
	/* The app's list: the picked part is tinted blue, with a blue edge. */
	.part {
		display: grid;
		grid-template-columns: 5rem minmax(0, 1fr);
		grid-template-rows: auto auto;
		align-items: center;
		column-gap: var(--space-xs);
		padding: var(--space-3xs);
		border-radius: var(--radius-sm);
		color: var(--color-ink-2);
		font-size: var(--text-sm);
		text-decoration: none;
	}
	.part:hover {
		background: var(--color-paper-3);
		color: var(--color-ink-2);
	}
	.part[aria-current='true'] {
		background: var(--color-picked);
		box-shadow: inset 2px 0 0 var(--color-accent);
	}
	/* The renders carry a title in their top fifth: a wide crop from the bottom leaves the part. */
	.part img {
		grid-row: 1 / 3;
		width: 100%;
		aspect-ratio: 16 / 9;
		object-fit: cover;
		object-position: 50% 100%;
		border-radius: 4px;
		background: var(--color-light-table);
	}
	.name {
		align-self: end;
		color: var(--color-ink);
		font-weight: 500;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.qty {
		align-self: start;
		color: var(--color-muted);
	}

	/* ------------------------------------------------------------ the viewer */
	/* It stays in view while the list scrolls past it. */
	.viewer {
		position: sticky;
		top: calc(var(--nav-h) + var(--space-md));
		border: 1px solid var(--color-rule-2);
		border-radius: var(--radius-md);
		overflow: hidden;
	}
	.view {
		position: relative;
		aspect-ratio: 4 / 3;
		max-height: 55vh;
		width: 100%;
		background: var(--color-stage);
	}
	canvas {
		width: 100%;
		height: 100%;
		touch-action: pan-y;
		cursor: grab;
	}
	canvas:active {
		cursor: grabbing;
	}
	.state {
		position: absolute;
		inset: auto 0 var(--space-sm);
		text-align: center;
		color: var(--color-muted);
		font-size: var(--text-sm);
		opacity: 0;
		transition: opacity var(--dur-mid) var(--ease-out);
		pointer-events: none;
	}
	[data-state='loading'] .state {
		opacity: 1;
	}
	[data-state='error'] .state {
		opacity: 1;
		color: var(--color-danger);
	}
	.info {
		display: grid;
		gap: var(--space-2xs);
		padding: var(--space-sm);
		border-top: 1px solid var(--color-rule-2);
		font-size: var(--text-sm);
	}
	.info h3 {
		font-size: var(--text-lg);
	}
	.meta,
	.hint {
		color: var(--color-muted);
	}
	.downloads {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2xs);
		margin-top: var(--space-2xs);
	}
	.hint code {
		color: var(--color-ink-2);
		font-size: 0.9em;
	}
	.touch {
		display: none;
	}
	@media (hover: none) {
		.mouse {
			display: none;
		}
		.touch {
			display: inline;
		}
	}

	/* One column: the viewer above the list, scrolled back into view on each choice. */
	@media (width < 60rem) {
		.parts {
			grid-template-columns: minmax(0, 1fr);
		}
		.viewer {
			position: static;
			order: -1;
		}
		.view {
			aspect-ratio: auto;
			height: min(40vh, 70vw);
		}
	}
</style>
