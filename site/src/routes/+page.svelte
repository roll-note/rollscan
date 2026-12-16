<script lang="ts">
	import BeforeAfter from '#lib/components/BeforeAfter.svelte';
	import LiveView from '#lib/components/LiveView.svelte';
	import Meta from '#lib/components/Meta.svelte';
	import ModelStage from '#lib/components/ModelStage.svelte';

	let { data } = $props();

	// The app's window: one screenshot per tab, as the app has its tabs.
	let screen = $state(0);
	const two = (n: number) => String(n).padStart(2, '0');
</script>

<Meta
	title="Rollscan: an open-source film scanner that centers every frame"
	description="A 3D-printed film scanner you build yourself. An Arduino advances the film, your camera shoots every frame, and the software centers each one by itself. MIT licensed."
/>

<!-- ------------------------------------------------------------ hero -->
<section class="hero wrap" aria-labelledby="hero-title">
	<div class="hero__text">
		<h1 id="hero-title">Every frame, centered.</h1>
		<p class="lede">
			An open-source film scanner you print and build yourself. An Arduino advances the film, your
			camera shoots it, and the app centers every frame by itself.
		</p>
		<div class="actions">
			<a class="btn btn--primary" href="/docs/build-guide/">Read the build guide</a>
			<a class="btn" href="/download/">Download {data.v}</a>
		</div>
	</div>
	<div class="hero__model">
		<ModelStage fallback={data.assembly} float />
	</div>
</section>

<!-- ------------------------------------------------------------ the loop -->
<section class="wrap block" aria-labelledby="loop-title">
	<div class="head">
		<h2 id="loop-title" class="statement">Advance. Find the frame. Center it. Shoot.</h2>
		<div class="head__text">
			<p>
				The app looks at the film through your camera’s live view. It finds the clear gaps between
				frames, nudges the film until the frame sits in the middle, shoots, checks the shot, and
				moves on to the next one. A whole roll, without you.
			</p>
			<p class="links">
				<a href="/docs/how-it-works/">How it works</a>
				<a href="/docs/frame-detection/">Frame detection, in depth</a>
			</p>
		</div>
	</div>
	<LiveView photo={data.photo} />
	<dl class="facts">
		<div>
			<dt>Frame sizes</dt>
			<dd>{data.facts.sizes}</dd>
			<dd class="note">35mm, panoramic and 120</dd>
		</div>
		<div>
			<dt>Printed parts</dt>
			<dd>{data.facts.parts}</dd>
			<dd class="note">One base, then a kit for your film</dd>
		</div>
		<div>
			<dt>Soldering</dt>
			<dd>None</dd>
			<dd class="note">Everything plugs in with jumper wires</dd>
		</div>
		<div>
			<dt>Licence</dt>
			<dd>MIT</dd>
			<dd class="note">The parts, the firmware and the app</dd>
		</div>
	</dl>
</section>

<!-- ------------------------------------------------------------ convert -->
<section class="wrap block" aria-labelledby="convert-title">
	<div class="head">
		<h2 id="convert-title" class="statement">Negative in. Positive out.</h2>
		<div class="head__text">
			<p>
				Convert turns each RAW file into a positive, colour or black and white. Draw the film’s base
				and the frame, pick the black and white points on the picture, adjust by hand, then save
				TIFF or JPEG, or send them to RollNote. It is a beta.
			</p>
			<p class="links"><a href="/docs/negative-conversion/">Negative to positive</a></p>
		</div>
	</div>
	<BeforeAfter
		photo={data.photo}
		alt="A radio telescope under trees, on black and white film: the negative on the left of the line, the positive Convert made of it on the right."
	/>
</section>

<!-- ------------------------------------------------------------ the window -->
<section class="wrap block" aria-labelledby="window-title">
	<div class="head">
		<h2 id="window-title" class="statement">One window, the whole roll.</h2>
		<div class="head__text">
			<p>
				Set up, calibrate, scan and convert, in one app that drives your camera over USB. On Linux,
				Windows and macOS.
			</p>
			<p class="links"><a href="/docs/using-the-app/">Using the app</a></p>
		</div>
	</div>
	<div class="window">
		<div class="segmented" role="group" aria-label="The app's tabs">
			{#each data.screens as s, i (s.label)}
				<button
					type="button"
					aria-pressed={i === screen}
					aria-controls="screen"
					onclick={() => (screen = i)}
				>
					{s.label}
				</button>
			{/each}
		</div>
		<!-- All of them in one place, the others invisible: a tab shows at once. -->
		<figure class="screen" id="screen">
			{#each data.screens as s, i (s.label)}
				<img
					src={s.picture.src}
					srcset={s.picture.srcset}
					sizes="(max-width: 82rem) 100vw, 82rem"
					width={s.picture.width}
					height={s.picture.height}
					alt={s.alt}
					loading="lazy"
					class:shown={i === screen}
				/>
			{/each}
		</figure>
		<p class="caption" aria-live="polite">{data.screens[screen].text}</p>
	</div>
</section>

<!-- ------------------------------------------------------------ the build -->
<section class="wrap block" aria-labelledby="build-title">
	<div class="head">
		<h2 id="build-title" class="statement">An afternoon to build.</h2>
		<div class="head__text">
			<p>
				An afternoon of printing and assembly, then an hour of setup. The build guide goes from a
				pile of parts to a first scanned roll.
			</p>
			<p class="links"><a href="/docs/build-guide/">The build guide</a></p>
		</div>
	</div>
	<ol class="build">
		{#each data.build as b, i (b.title)}
			<li>
				<span class="num" aria-hidden="true">{two(i + 1)}</span>
				<div>
					<h3>{b.title}</h3>
					<p>{b.text}</p>
					<p class="links">
						{#each b.links as l (l.href)}<a href={l.href}>{l.label}</a>{/each}
					</p>
				</div>
			</li>
		{/each}
	</ol>
</section>

<!-- ------------------------------------------------------------ where it stands -->
<section class="wrap block" aria-labelledby="status-title">
	<div class="head">
		<h2 id="status-title" class="statement">Where it stands.</h2>
		<div class="head__text">
			<p>
				A working prototype, run on a real scanner. What has been tried on it, and what hasn’t yet,
				said plainly.
			</p>
			<p class="links"><a href="/status/">Status and roadmap</a></p>
		</div>
	</div>
	<div class="stands">
		<dl class="rows">
			{#each data.films as f (f.film)}
				<div>
					<dt>{f.film}</dt>
					<dd>
						{f.sizes.join(', ')}
						<span class="proof proof--proven">Printed and tested</span>
					</dd>
				</div>
			{/each}
		</dl>
		<ul class="rows">
			{#each data.levels as l (l.proof)}
				<li>
					<span class="proof proof--{l.proof}">{l.label}</span>
					<span>{l.items.join(', ')}.</span>
				</li>
			{/each}
		</ul>
	</div>
</section>

<!-- ------------------------------------------------------------ end -->
<section class="end" aria-labelledby="end-title">
	<div class="wrap">
		<h2 id="end-title" class="end__title">Built one? Tell us how it went.</h2>
		<p class="lede">
			A report from a real build helps most: the 120 parts, a camera other than the X-T5, negatives
			the detection got wrong.
		</p>
		<div class="actions">
			<a class="btn btn--primary" href="/docs/build-guide/">Start with the build guide</a>
			<a class="btn" href="/docs/contributing/">How to contribute</a>
		</div>
	</div>
</section>

<style>
	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-xs);
		margin-top: var(--space-lg);
	}
	.lede {
		max-width: 36rem;
		margin-top: var(--space-lg);
		color: var(--color-ink-2);
		font-size: clamp(1.125rem, 1vw + 0.85rem, 1.3125rem);
		line-height: 1.55;
	}

	/* ------------------------------------------------------------ hero */
	/* The headline as large as roll-note.com's, the scanner beside it on its light. */
	.hero {
		display: grid;
		grid-template-columns: minmax(0, 11fr) minmax(0, 10fr);
		align-items: center;
		gap: var(--space-lg);
		min-height: calc(100dvh - var(--nav-h) - var(--space-xl));
		padding-block: var(--space-xl) var(--space-2xl);
	}
	h1 {
		font-size: clamp(3.25rem, 7.2vw, 7.75rem);
		font-weight: 650;
		letter-spacing: -0.05em;
		line-height: 0.92;
	}
	.hero__model {
		margin-inline-end: calc(-1 * var(--space-xl));
	}

	/* ------------------------------------------------------------ blocks */
	/* Each part of the page: a statement on the left, what it means on the right, then the
	 * thing itself, the whole width. */
	.block {
		padding-top: var(--space-4xl);
	}
	.head {
		display: grid;
		grid-template-columns: minmax(0, 7fr) minmax(0, 5fr);
		align-items: end;
		gap: var(--space-xl);
		margin-bottom: var(--space-xl);
	}
	.statement {
		font-size: var(--text-statement);
		font-weight: 650;
		letter-spacing: -0.045em;
		line-height: 0.98;
	}
	.head__text p:not(.links) {
		color: var(--color-ink-2);
		font-size: var(--text-lg);
		line-height: 1.55;
	}
	.head__text .links {
		margin-top: var(--space-2xs);
	}

	/* ------------------------------------------------------------ facts */
	.facts {
		display: grid;
		grid-template-columns: repeat(4, minmax(0, 1fr));
		gap: var(--space-lg);
		margin: var(--space-xl) 0 0;
		padding-top: var(--space-lg);
		border-top: 1px solid var(--color-rule-2);
	}
	.facts div {
		display: grid;
		align-content: start;
		gap: var(--space-3xs);
	}
	.facts dt {
		color: var(--color-muted);
		font-size: var(--text-sm);
	}
	.facts dd {
		margin: 0;
		color: var(--color-ink);
		font-size: var(--text-2xl);
		font-weight: 600;
		letter-spacing: -0.03em;
	}
	.facts .note {
		color: var(--color-muted);
		font-size: var(--text-sm);
		font-weight: 400;
		letter-spacing: 0;
	}

	/* ------------------------------------------------------------ the window */
	.window {
		display: grid;
		justify-items: center;
		gap: var(--space-md);
	}
	.screen {
		position: relative;
		display: grid;
		width: 100%;
		margin: 0;
		border: 1px solid var(--color-rule-2);
		border-radius: var(--radius-md);
		overflow: hidden;
		background: var(--color-surface);
		box-shadow: 0 40px 120px -40px var(--color-glow);
	}
	.screen img {
		grid-area: 1 / 1;
		width: 100%;
		visibility: hidden;
	}
	.screen img.shown {
		visibility: visible;
	}
	.caption {
		max-width: 40rem;
		min-height: 3.2em;
		color: var(--color-muted);
		text-align: center;
	}

	/* ------------------------------------------------------------ the build */
	/* roll-note.com's numbered rows: the step's number large, what to do beside it. */
	.build {
		margin: 0;
		padding: 0;
		list-style: none;
		border-top: 1px solid var(--color-rule-2);
	}
	.build li {
		display: grid;
		grid-template-columns: minmax(6rem, 2fr) minmax(0, 10fr);
		gap: var(--space-lg);
		padding-block: var(--space-lg);
		border-bottom: 1px solid var(--color-rule-2);
	}
	.num {
		color: var(--color-accent-hi);
		font-size: var(--text-number);
		font-weight: 500;
		letter-spacing: -0.04em;
		line-height: 1;
		font-variant-numeric: tabular-nums;
	}
	.build h3 {
		font-size: var(--text-xl);
		letter-spacing: -0.025em;
	}
	.build p:not(.links) {
		max-width: 38rem;
		margin-top: var(--space-2xs);
		color: var(--color-ink-2);
		font-size: var(--text-lg);
		line-height: 1.55;
	}
	.build .links {
		margin-top: var(--space-3xs);
	}

	/* ------------------------------------------------------------ where it stands */
	.stands {
		display: grid;
		grid-template-columns: minmax(0, 5fr) minmax(0, 7fr);
		gap: var(--space-xl);
	}
	.rows {
		margin: 0;
		padding: 0;
		list-style: none;
		border-top: 1px solid var(--color-rule-2);
	}
	.rows > * {
		display: grid;
		grid-template-columns: 9rem minmax(0, 1fr);
		gap: var(--space-sm);
		padding-block: var(--space-sm);
		border-bottom: 1px solid var(--color-rule-2);
		color: var(--color-ink-2);
	}
	dt {
		color: var(--color-ink);
		font-weight: 600;
	}
	.rows dd {
		display: grid;
		gap: var(--space-3xs);
		margin: 0;
	}

	/* ------------------------------------------------------------ end */
	/* The last word, under the scanner's light. */
	.end {
		margin-top: var(--space-4xl);
		padding-block: var(--space-3xl) var(--space-4xl);
		background: radial-gradient(
			ellipse 60% 70% at 50% 100%,
			var(--color-glow),
			var(--color-glow-soft) 50%,
			transparent 80%
		);
	}
	.end__title {
		max-width: 14ch;
		font-size: clamp(3rem, 7vw, 7rem);
		font-weight: 650;
		letter-spacing: -0.05em;
		line-height: 0.95;
	}

	/* ------------------------------------------------------------ narrow screens */
	@media (width < 64rem) {
		.hero {
			grid-template-columns: minmax(0, 1fr);
			min-height: 0;
		}
		.hero__model {
			margin-inline: 0;
		}
		.head,
		.stands {
			grid-template-columns: minmax(0, 1fr);
			gap: var(--space-md);
		}
		.facts {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
		.build li {
			grid-template-columns: 4.5rem minmax(0, 1fr);
		}
	}
	@media (width < 40rem) {
		.block {
			padding-top: var(--space-3xl);
		}
		.hero {
			padding-top: var(--space-lg);
		}
		.build li {
			grid-template-columns: minmax(0, 1fr);
			gap: var(--space-2xs);
		}
		.rows > * {
			grid-template-columns: minmax(0, 1fr);
			gap: var(--space-3xs);
		}
		.actions .btn {
			flex: 1 1 auto;
		}
	}
</style>
