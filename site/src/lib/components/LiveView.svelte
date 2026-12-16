<script lang="ts">
	// What the scanner does, frame after frame, drawn as the app draws its live view: the film
	// moves on, the app finds the gaps between frames (red) and the frame's centre (green), sees
	// it is off the middle of the picture (white), nudges the film, and shoots once it sits there.
	// The frames are a real negative, cut from the photo of the Convert screenshots. Still, and
	// centred, when the visitor asks for reduced motion or the section is out of sight.
	import { onMount } from 'svelte';

	import type { Picture } from '#lib/server/images.js';

	let { photo }: { photo: Picture } = $props();

	/** Where each frame of the strip looks in the photo: one roll, a few shots of one place. */
	const SHOTS = ['18% 40%', '62% 70%', '85% 25%', '40% 85%', '10% 70%', '55% 30%'];
	const FRAMES = [...SHOTS, ...SHOTS, ...SHOTS];
	/** How far off the motor lands before the nudge, in frame widths. */
	const MISS = [0.11, -0.08, 0.14, -0.12, 0.07, -0.1];

	type Phase = 'moving' | 'found' | 'nudging' | 'centered' | 'shot';
	let phase = $state<Phase>('centered');
	let jump = $state(false);
	let at = $state(SHOTS.length);
	let off = $state(0);
	let count = $state(12);

	const STATUS: Record<Phase, () => string> = {
		moving: () => 'Moving the film one frame',
		found: () => `Frame found, ${Math.round(Math.abs(off) * 240)} px off the middle`,
		nudging: () => 'Nudging the film',
		centered: () => 'Centred, shooting',
		shot: () => `Saved roll_${String(count).padStart(2, '0')}.RAF`,
	};

	let figure: HTMLElement;

	onMount(() => {
		if (matchMedia('(prefers-reduced-motion: reduce)').matches) return;
		let timer: ReturnType<typeof setTimeout> | undefined;
		let visible = false;
		const wait = (ms: number) => new Promise((r) => (timer = setTimeout(r, ms)));

		async function cycle() {
			while (visible) {
				phase = 'moving';
				at += 1;
				off = MISS[at % MISS.length];
				await wait(1300);
				phase = 'found';
				await wait(1100);
				phase = 'nudging';
				off = 0;
				await wait(700);
				phase = 'centered';
				await wait(500);
				count = (count % 36) + 1;
				phase = 'shot';
				await wait(1300);
				// Back one roll's length, out of sight: the same shots are there.
				if (at >= SHOTS.length * 2) {
					jump = true;
					at -= SHOTS.length;
					await wait(40);
					jump = false;
				}
			}
		}

		const seen = new IntersectionObserver(([entry]) => {
			const was = visible;
			visible = entry.isIntersecting;
			if (visible && !was) cycle();
			if (!visible) clearTimeout(timer);
		});
		seen.observe(figure);
		return () => {
			visible = false;
			clearTimeout(timer);
			seen.disconnect();
		};
	});

	const marks = $derived(phase === 'found' || phase === 'nudging' || phase === 'centered');
</script>

<figure class="live" bind:this={figure} data-phase={phase}>
	<div class="view" aria-hidden="true">
		<div
			class="strip"
			class:jump
			style:--at={at}
			style:--off={off}
			style:--photo={`url(${photo.src})`}
		>
			{#each FRAMES as shot, i (i)}
				<div class="frame" style:--shot={shot}>
					{#if i === at}
						<span class="gap gap--left" class:on={marks}></span>
						<span class="gap gap--right" class:on={marks}></span>
						<span class="centre" class:on={marks}></span>
					{/if}
				</div>
			{/each}
		</div>
		<span class="middle"></span>
		<span class="flash" class:on={phase === 'shot'}></span>
	</div>
	<figcaption>
		<span class="frame-no">Frame {count} of 36</span>
		<span class="status" aria-live="off">{STATUS[phase]()}</span>
		<span class="legend">
			<span class="key key--gap">Gaps between frames</span>
			<span class="key key--frame">Frame centre</span>
			<span class="key key--middle">Middle of the picture</span>
		</span>
	</figcaption>
</figure>

<style>
	.live {
		--frame-w: clamp(12rem, 27vw, 24rem);
		--frame-h: calc(var(--frame-w) * 2 / 3);
		--gap-w: calc(var(--frame-w) * 0.07);
		--pitch: calc(var(--frame-w) + var(--gap-w));
		margin: 0;
		border: 1px solid var(--color-rule-2);
		border-radius: var(--radius-md);
		overflow: hidden;
		background: var(--color-surface);
	}
	/* The film over the scanner's light, seen by the camera. */
	.view {
		position: relative;
		height: calc(var(--frame-h) * 1.55);
		overflow: hidden;
		background: radial-gradient(ellipse 70% 120% at 50% 50%, var(--color-light-table), #8d8d93);
	}
	/* The strip: clear base between the frames, sprocket holes above and below, and the
	 * frame to show slid to the middle, give or take the motor's miss. */
	.strip {
		position: absolute;
		top: 50%;
		left: 50%;
		display: flex;
		gap: var(--gap-w);
		padding: calc(var(--frame-h) * 0.16) 0;
		background: var(--color-film-base);
		translate: calc(
				-1 * (var(--at) * var(--pitch) + var(--frame-w) / 2) + var(--off) * var(--frame-w)
			) -50%;
		transition: translate 1.1s var(--ease-in-out);
	}
	.strip::before,
	.strip::after {
		content: '';
		position: absolute;
		inset-inline: 0;
		height: calc(var(--frame-h) * 0.07);
		background: repeating-linear-gradient(
			90deg,
			transparent 0 calc(var(--frame-w) * 0.035),
			var(--color-light-table) calc(var(--frame-w) * 0.035) calc(var(--frame-w) * 0.075)
		);
	}
	.strip::before {
		top: calc(var(--frame-h) * 0.045);
	}
	.strip::after {
		bottom: calc(var(--frame-h) * 0.045);
	}
	[data-phase='nudging'] .strip {
		transition-duration: 0.6s;
	}
	.strip.jump {
		transition: none;
	}
	/* A negative: the photo, inverted, each frame looking at a different part of it. */
	.frame {
		position: relative;
		flex: none;
		width: var(--frame-w);
		height: var(--frame-h);
		background: var(--photo) var(--shot) / 260% auto no-repeat;
		filter: brightness(1.6) invert(1) contrast(1.15);
	}
	/* The app's overlay: it is drawn on the frame, so it moves with the film when nudged. The
	 * filter of the frame is undone for it. */
	.gap,
	.centre {
		position: absolute;
		top: -14%;
		bottom: -14%;
		opacity: 0;
		filter: invert(1);
		transition: opacity var(--dur-short) var(--ease-out);
	}
	.gap {
		width: var(--gap-w);
		border: 2px solid var(--color-mark-gap);
		border-radius: 2px;
	}
	.gap--left {
		right: 100%;
	}
	.gap--right {
		left: 100%;
	}
	.centre {
		left: 50%;
		border-left: 2px solid var(--color-mark-frame);
	}
	.on {
		opacity: 1;
	}
	.middle {
		position: absolute;
		inset-block: 0;
		left: 50%;
		border-left: 1px dashed var(--color-accent-ink);
		opacity: 0.55;
	}
	.flash {
		position: absolute;
		inset: 0;
		background: var(--color-ink);
		opacity: 0;
		transition: opacity 0.5s var(--ease-out);
		pointer-events: none;
	}
	.flash.on {
		opacity: 0.45;
		transition-duration: 40ms;
	}

	/* The app's toolbar under the picture */
	figcaption {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-2xs) var(--space-md);
		padding: var(--space-xs) var(--space-sm);
		border-top: 1px solid var(--color-rule-2);
		color: var(--color-muted);
		font-size: var(--text-xs);
	}
	.frame-no {
		color: var(--color-ink);
		font-weight: 600;
		font-variant-numeric: tabular-nums;
	}
	.status {
		min-width: 16rem;
		color: var(--color-ink-2);
		font-variant-numeric: tabular-nums;
	}
	[data-phase='centered'] .status,
	[data-phase='shot'] .status {
		color: var(--color-ok);
	}
	.legend {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2xs) var(--space-sm);
		margin-inline-start: auto;
	}
	.key {
		display: inline-flex;
		align-items: center;
		gap: 0.4em;
	}
	.key::before {
		content: '';
		width: 0.9em;
		height: 0;
		border-top: 2px solid;
	}
	.key--gap::before {
		border-color: var(--color-mark-gap);
	}
	.key--frame::before {
		border-color: var(--color-mark-frame);
	}
	.key--middle::before {
		border-top: 1px dashed var(--color-ink-2);
	}
	@media (max-width: 40rem) {
		.legend {
			margin-inline-start: 0;
		}
		.status {
			min-width: 0;
		}
	}
</style>
