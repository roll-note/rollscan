<script lang="ts">
	// The negative and the positive of one frame, side by side as the app's Before / after shows
	// them: drag the line, or move it with the arrow keys. The positive is the photo of the
	// Convert screenshots; the negative is the same photo, inverted.
	import type { Picture } from '#lib/server/images.js';

	let { photo, alt }: { photo: Picture; alt: string } = $props();

	let split = $state(50);
</script>

<figure class="compare" style:--split={`${split}%`}>
	<div class="view">
		<img
			class="positive"
			src={photo.src}
			srcset={photo.srcset}
			sizes="(max-width: 82rem) 100vw, 82rem"
			width={photo.width}
			height={photo.height}
			{alt}
			loading="lazy"
		/>
		<img
			class="negative"
			src={photo.src}
			srcset={photo.srcset}
			sizes="(max-width: 82rem) 100vw, 82rem"
			width={photo.width}
			height={photo.height}
			alt=""
			loading="lazy"
		/>
		<span class="label label--before">Negative</span>
		<span class="label label--after">Positive</span>
		<span class="handle" aria-hidden="true"></span>
		<input
			type="range"
			min="0"
			max="100"
			step="0.5"
			bind:value={split}
			aria-label="Where the negative ends and the positive starts"
		/>
	</div>
</figure>

<style>
	.compare {
		margin: 0;
	}
	.view {
		position: relative;
		overflow: hidden;
		border-radius: var(--radius-md);
		background: var(--color-surface);
		user-select: none;
	}
	img {
		width: 100%;
	}
	/* The negative covers the left of the line: inverted, with the warm grey of a film base. */
	.negative {
		position: absolute;
		inset: 0;
		height: 100%;
		filter: invert(1) sepia(0.25) contrast(0.8);
		clip-path: inset(0 calc(100% - var(--split)) 0 0);
	}
	.label {
		position: absolute;
		top: var(--space-sm);
		padding: 0.3rem 0.6rem;
		border-radius: var(--radius-sm);
		background: var(--color-scrim);
		color: var(--color-ink);
		font-size: var(--text-xs);
		font-weight: 500;
		pointer-events: none;
	}
	.label--before {
		left: var(--space-sm);
	}
	.label--after {
		right: var(--space-sm);
	}
	.handle {
		position: absolute;
		inset-block: 0;
		left: var(--split);
		width: 2px;
		translate: -50% 0;
		background: var(--color-ink);
		pointer-events: none;
	}
	.handle::after {
		content: '';
		position: absolute;
		top: 50%;
		left: 50%;
		width: 0.75rem;
		height: 2.75rem;
		translate: -50% -50%;
		border-radius: var(--radius-pill);
		background: var(--color-ink);
		box-shadow: var(--shadow-raise);
	}
	/* The whole picture is the slider: drag anywhere on it. */
	input {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		margin: 0;
		opacity: 0;
		cursor: ew-resize;
		/* a vertical swipe still scrolls the page */
		touch-action: pan-y;
	}
	.view:has(input:focus-visible) {
		outline: 2px solid var(--color-focus);
		outline-offset: 3px;
	}
</style>
