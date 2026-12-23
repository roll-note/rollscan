<script lang="ts">
	// The assembled scanner in 3D, from the CAD model (site/static/models, made by
	// site/scripts/assembly_glb.py). `float`: no frame, the model over the light it scans on,
	// for the home page. Without WebGL or JavaScript, the render from hardware/images stands in.
	import { onMount } from 'svelte';

	import type { Picture } from '#lib/server/images.js';

	let {
		fallback,
		wide = false,
		float = false,
	}: { fallback: Picture; wide?: boolean; float?: boolean } = $props();

	const MODELS = [
		{ label: '35mm', src: '/models/assembly_35mm.glb' },
		{ label: '120', src: '/models/assembly_120.glb' },
	];

	let stage: HTMLElement;
	let view: HTMLElement;
	let phase: 'idle' | 'loading' | 'ready' | 'fallback' = $state('idle');
	let shown = $state(MODELS[0].src);
	let viewer: import('#lib/viewer.js').Viewer | undefined;

	async function show(src: string) {
		if (!viewer) return;
		shown = src;
		phase = 'loading';
		try {
			if (await viewer.show(src)) phase = 'ready';
		} catch {
			phase = 'fallback';
		}
	}

	onMount(() => {
		// WebGL can be off (old devices, some privacy settings): the render stands in then.
		let webgl = false;
		try {
			webgl = !!document.createElement('canvas').getContext('webgl2');
		} catch {}
		if (!webgl) {
			phase = 'fallback';
			return;
		}
		let gone = false;
		// three.js and the model load once the stage is about to be seen.
		const start = new IntersectionObserver(
			async ([entry]) => {
				if (!entry.isIntersecting) return;
				start.disconnect();
				const { createViewer } = await import('#lib/viewer.js');
				if (gone) return;
				viewer = createViewer(view);
				show(shown);
			},
			{ rootMargin: '200px' },
		);
		start.observe(stage);
		return () => {
			gone = true;
			start.disconnect();
			viewer?.dispose();
		};
	});
</script>

<figure class="stage" class:wide class:float data-state={phase} bind:this={stage}>
	<div class="view" bind:this={view}>
		<canvas
			aria-label="The assembled scanner in 3D. Drag to turn it, Ctrl and scroll or pinch to zoom."
		></canvas>
		<p class="loading">Loading the model…</p>
		<img
			class="fallback"
			src={fallback.src}
			srcset={fallback.srcset}
			sizes="(max-width: 60rem) 100vw, 60rem"
			width={fallback.width}
			height={fallback.height}
			alt="Render of the scanner set up for 35mm: the deck on two legs, the film insert, the pressure frame and the sprocket."
			loading="lazy"
		/>
	</div>
	<figcaption>
		<div class="segmented" role="group" aria-label="Film">
			{#each MODELS as m (m.src)}
				<button type="button" aria-pressed={shown === m.src} onclick={() => show(m.src)}>
					{m.label}
				</button>
			{/each}
		</div>
		<span class="hint">
			<span class="mouse">Drag to turn, Ctrl + scroll to zoom.</span>
			<span class="touch">Drag sideways to turn, pinch to zoom.</span>
		</span>
	</figcaption>
</figure>

<noscript>
	<style>
		.stage .fallback {
			display: block !important;
		}
		.stage figcaption {
			display: none !important;
		}
	</style>
</noscript>

<style>
	.stage {
		margin: 0;
		border: 1px solid var(--color-rule-2);
		border-radius: var(--radius-md);
		overflow: hidden;
		background: var(--color-stage);
	}
	.view {
		position: relative;
		aspect-ratio: 4 / 3;
	}
	/* Wide pages: a letterbox, so what follows stays in sight */
	.wide .view {
		aspect-ratio: 21 / 9;
		max-height: 62vh;
		width: 100%;
	}
	canvas {
		width: 100%;
		height: 100%;
		/* a vertical swipe scrolls the page; viewer.ts keeps sideways drags and pinches */
		touch-action: pan-y;
		cursor: grab;
	}
	canvas:active {
		cursor: grabbing;
	}
	.loading {
		position: absolute;
		inset: auto 0 var(--space-sm);
		text-align: center;
		color: var(--color-muted);
		font-size: var(--text-sm);
		opacity: 0;
		transition: opacity var(--dur-mid) var(--ease-out);
		pointer-events: none;
	}
	[data-state='loading'] .loading {
		opacity: 1;
	}
	.fallback {
		display: none;
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: cover;
		object-position: 50% 30%;
		background: var(--color-light-table);
	}
	[data-state='fallback'] .fallback {
		display: block;
	}
	[data-state='fallback'] figcaption {
		display: none;
	}
	/* The app's toolbar under the picture ("Before / after", "Clipping", the zoom) */
	figcaption {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-xs);
		padding: var(--space-2xs) var(--space-xs);
		border-top: 1px solid var(--color-rule-2);
		background: var(--color-page);
	}
	.hint {
		color: var(--color-muted);
		font-size: var(--text-xs);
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
	@media (max-width: 40rem) {
		.wide .view {
			aspect-ratio: 4 / 3;
		}
	}

	/* ------------------------------------------------------------ floating */
	/* The scanner sits over its light: a cold glow from under it, the edges of the view fading
	 * into the page, and the film choice under it, quiet. */
	.float {
		--color-stage: transparent;
		position: relative;
		border: 0;
		border-radius: 0;
		overflow: visible;
		background: none;
	}
	.float::before {
		content: '';
		position: absolute;
		inset: 10% 5% 18%;
		background: radial-gradient(
			ellipse 50% 45% at 50% 55%,
			var(--color-glow),
			var(--color-glow-soft) 55%,
			transparent 75%
		);
		pointer-events: none;
	}
	.float .view {
		aspect-ratio: 5 / 4;
		mask-image: radial-gradient(ellipse 62% 60% at 50% 52%, #000 60%, transparent 100%);
	}
	.float figcaption {
		position: relative;
		justify-content: center;
		gap: var(--space-md);
		border: 0;
		background: none;
	}
	.float .fallback {
		object-fit: contain;
		background: none;
	}
</style>
