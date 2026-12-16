<script lang="ts">
	import Meta from '#lib/components/Meta.svelte';
	import ModelStage from '#lib/components/ModelStage.svelte';

	let { data } = $props();

	// The build, step by step: the picked step's picture in the viewer, as the app shows the
	// picked negative.
	let active = $state(0);
</script>

<Meta
	title="Rollscan: an open-source film scanner that centers every frame"
	description="A 3D-printed film scanner you build yourself. An Arduino advances the film, your camera shoots every frame, and the software centers each one by itself. MIT licensed."
/>

<section class="hero wrap" aria-labelledby="hero-title">
	<div class="hero__text">
		<h1 id="hero-title">Every frame, centered by itself.</h1>
		<div class="hero__aside">
			<p class="lede">
				An open-source film scanner you print and build yourself: an Arduino advances the film, your
				camera shoots it, and the app centers every frame.
			</p>
			<div class="actions">
				<a class="btn btn--primary" href="/docs/build-guide/">Read the build guide</a>
				<a class="btn" href="/download/">Download {data.v}</a>
			</div>
		</div>
	</div>
	<ModelStage fallback={data.assembly} wide />
</section>

<section class="loop wrap" aria-labelledby="loop-title">
	<div class="loop__text">
		<h2 id="loop-title">How it scans</h2>
		<p>
			The app finds the clear gaps between frames in the camera’s live view, and moves the film
			until the frame sits in the middle. It checks every shot it keeps.
		</p>
		<p class="links">
			<a href="/docs/how-it-works/">How it works</a>
			<a href="/docs/frame-detection/">Frame detection</a>
		</p>
	</div>
	<ol class="loop__steps" aria-label="The scanning loop">
		<li>Look at the film through the live view</li>
		<li>Find the gaps between frames</li>
		<li class="ask">Is the frame centered?</li>
		<li class="ends">
			<p><span class="no">Not yet:</span> nudge the film, look again</p>
			<p><span class="yes">Centered:</span> shoot, check the shot, advance one frame</p>
		</li>
	</ol>
</section>

<section class="path wrap" aria-labelledby="path-title">
	<h2 id="path-title">From a pile of parts to a scanned roll</h2>
	<div class="path__window">
		<ol class="path__steps">
			{#each data.steps as s, i (s.title)}
				<li class:active={i === active}>
					<button
						type="button"
						aria-pressed={i === active}
						aria-controls="path-picture"
						onclick={() => (active = i)}
					>
						<span class="num">{i + 1}</span>
						<span>{s.title}</span>
					</button>
					<div class="body">
						<p>{s.text}</p>
						<p class="links">
							{#each s.links as l (l.href)}<a href={l.href}>{l.label}</a>{/each}
						</p>
						<!-- On a narrow screen each step shows its own picture. -->
						<figure class="inline" class:light={s.light}>
							<img
								src={s.picture.src}
								srcset={s.picture.srcset}
								sizes="100vw"
								width={s.picture.width}
								height={s.picture.height}
								alt={s.alt}
								loading="lazy"
							/>
						</figure>
					</div>
				</li>
			{/each}
		</ol>
		<figure class="path__viewer" id="path-picture" class:light={data.steps[active].light}>
			<!-- All six in one place, the others invisible: they load as the section nears, so a
			     pick shows at once. -->
			{#each data.steps as s, i (s.title)}
				<img
					src={s.picture.src}
					srcset={s.picture.srcset}
					sizes="(max-width: 78rem) 60vw, 48rem"
					width={s.picture.width}
					height={s.picture.height}
					alt={s.alt}
					loading="lazy"
					class:shown={i === active}
				/>
			{/each}
		</figure>
	</div>
</section>

<div class="facts wrap">
	<section aria-labelledby="formats-title">
		<h2 id="formats-title">The film it takes</h2>
		<dl class="rows">
			{#each data.films as f (f.film)}
				<div>
					<dt>{f.film}</dt>
					<dd>
						<span>{f.sizes.join(', ')}</span>
						<span class="proof proof--proven">Printed and tested</span>
					</dd>
				</div>
			{/each}
		</dl>
	</section>

	<section aria-labelledby="status-title">
		<h2 id="status-title">Where it stands</h2>
		<ul class="rows">
			{#each data.levels as l (l.proof)}
				<li>
					<span class="proof proof--{l.proof}">{l.label}</span>
					<span>{l.items.join(', ')}.</span>
				</li>
			{/each}
		</ul>
		<p class="links"><a href="/status/">Status and roadmap</a></p>
	</section>
</div>

<section class="end wrap" aria-labelledby="end-title">
	<h2 id="end-title">Built one? <span class="nowrap">Tell us how it went.</span></h2>
	<p>
		A report from a real build helps most: the 120 parts, a camera other than the X-T5, negatives
		the detection got wrong.
	</p>
	<div class="actions">
		<a class="btn btn--primary" href="/docs/build-guide/">Start with the build guide</a>
		<a class="btn" href="/docs/contributing/">How to contribute</a>
	</div>
</section>

<style>
	section,
	.facts {
		margin-top: var(--space-3xl);
	}
	h2 {
		font-size: var(--text-2xl);
		letter-spacing: -0.025em;
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-xs);
	}
	.nowrap {
		white-space: nowrap;
	}

	/* ------------------------------------------------------------ hero */
	.hero {
		margin-top: var(--space-2xl);
	}
	.hero__text {
		display: grid;
		grid-template-columns: minmax(0, 7fr) minmax(0, 5fr);
		gap: var(--space-xl);
		align-items: end;
		margin-bottom: var(--space-xl);
	}
	h1 {
		font-size: var(--text-display);
		letter-spacing: -0.04em;
		line-height: 1;
	}
	.lede {
		color: var(--color-ink-2);
		font-size: var(--text-lg);
		line-height: 1.5;
	}
	.hero__aside .actions {
		margin-top: var(--space-md);
	}

	/* ------------------------------------------------------------ the loop */
	.loop {
		display: grid;
		grid-template-columns: minmax(0, 5fr) minmax(0, 7fr);
		gap: var(--space-xl);
		align-items: start;
	}
	.loop__text p:not(.links) {
		max-width: 30rem;
		margin-top: var(--space-sm);
		font-size: var(--text-lg);
		line-height: 1.5;
	}
	.loop__text .links {
		margin-top: var(--space-xs);
	}
	/* The steps on a rail: a dot per step, blue where the app decides. */
	.loop__steps {
		margin: 0;
		padding: 0;
		list-style: none;
		color: var(--color-ink);
		font-weight: 500;
	}
	.loop__steps > li {
		position: relative;
		padding: 0 0 var(--space-md) var(--space-lg);
	}
	.loop__steps > li::before {
		content: '';
		position: absolute;
		left: 0.3125rem;
		top: 0.75rem;
		bottom: -0.75rem;
		border-left: 1px solid var(--color-rule);
	}
	.loop__steps > li::after {
		content: '';
		position: absolute;
		left: 0;
		top: 0.4rem;
		width: 0.6875rem;
		height: 0.6875rem;
		border: 1px solid var(--color-rule);
		border-radius: 50%;
		background: var(--color-page);
	}
	.loop__steps > li.ask::after {
		border-color: var(--color-accent);
		background: var(--color-accent);
	}
	.loop__steps > li.ends {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: var(--space-sm);
		padding-bottom: 0;
		font-weight: 400;
		color: var(--color-ink-2);
	}
	.loop__steps > li.ends::before,
	.loop__steps > li.ends::after {
		display: none;
	}
	.ends p {
		padding: var(--space-xs) var(--space-sm);
		border-top: 2px solid var(--color-rule);
		background: var(--color-paper);
		font-size: var(--text-sm);
	}
	.ends p:first-child {
		border-top-color: var(--color-warn);
	}
	.ends p:last-child {
		border-top-color: var(--color-ok);
	}
	.no,
	.yes {
		font-weight: 600;
	}
	.no {
		color: var(--color-warn);
	}
	.yes {
		color: var(--color-ok);
	}

	/* ------------------------------------------------------------ the build */
	/* The app's layout: the list on the left, the picked one's picture beside it. */
	.path__window {
		display: grid;
		grid-template-columns: minmax(18rem, 4fr) minmax(0, 7fr);
		margin-top: var(--space-lg);
		border: 1px solid var(--color-rule-2);
		border-radius: var(--radius-md);
		overflow: hidden;
	}
	.path__steps {
		margin: 0;
		padding: var(--space-2xs);
		list-style: none;
		border-right: 1px solid var(--color-rule-2);
	}
	.path__steps li + li {
		margin-top: 2px;
	}
	.path__steps button {
		display: flex;
		align-items: center;
		gap: var(--space-xs);
		width: 100%;
		min-height: var(--btn-h);
		padding: var(--space-2xs) var(--space-xs);
		border: 0;
		border-radius: var(--radius-sm);
		background: transparent;
		color: var(--color-ink-2);
		font: 500 var(--text-md) / 1.3 var(--font-body);
		text-align: start;
		cursor: pointer;
	}
	.path__steps button:hover {
		background: var(--color-paper-3);
		color: var(--color-ink);
	}
	.active button {
		background: var(--color-picked);
		box-shadow: inset 2px 0 0 var(--color-accent);
		color: var(--color-ink);
	}
	.active button:hover {
		background: var(--color-picked);
	}
	.num {
		flex: none;
		width: 1.25rem;
		color: var(--color-muted);
		font-variant-numeric: tabular-nums;
	}
	.active .num {
		color: var(--color-link);
	}
	.body {
		display: none;
		padding: var(--space-2xs) var(--space-xs) var(--space-sm) calc(var(--space-xs) * 2 + 1.25rem);
		font-size: var(--text-sm);
	}
	.active .body {
		display: block;
	}
	.body .links {
		margin-top: var(--space-3xs);
	}
	.inline {
		display: none;
	}
	.path__viewer {
		display: grid;
		place-items: center;
		margin: 0;
		padding: var(--space-md);
		background: var(--color-stage);
	}
	.path__viewer.light {
		background: var(--color-light-table);
	}
	.path__viewer img {
		grid-area: 1 / 1;
		max-height: 34rem;
		width: auto;
		object-fit: contain;
		visibility: hidden;
	}
	.path__viewer img.shown {
		visibility: visible;
	}

	/* ------------------------------------------------------------ formats and status */
	.facts {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: var(--space-xl);
	}
	.facts section {
		margin-top: 0;
	}
	.facts h2 {
		font-size: var(--text-xl);
	}
	/* The app's inspector: a row per fact, on hairlines. */
	.rows {
		margin: var(--space-sm) 0 0;
		padding: 0;
		list-style: none;
		border-top: 1px solid var(--color-rule-2);
	}
	.rows > * {
		display: grid;
		grid-template-columns: 8.5rem minmax(0, 1fr);
		gap: var(--space-sm);
		padding-block: var(--space-xs);
		border-bottom: 1px solid var(--color-rule-2);
		font-size: var(--text-sm);
	}
	dt {
		color: var(--color-ink);
		font-weight: 600;
	}
	dd {
		display: grid;
		gap: var(--space-3xs);
		margin: 0;
	}
	.facts .links {
		margin-top: var(--space-2xs);
	}

	/* ------------------------------------------------------------ end */
	.end {
		margin-bottom: var(--space-3xl);
		padding-top: var(--space-xl);
		border-top: 1px solid var(--color-rule-2);
	}
	.end p {
		max-width: 34rem;
		margin-top: var(--space-sm);
		font-size: var(--text-lg);
		line-height: 1.5;
	}
	.end .actions {
		margin-top: var(--space-lg);
	}

	/* ------------------------------------------------------------ narrow screens */
	@media (width < 60rem) {
		.hero__text,
		.loop,
		.facts {
			grid-template-columns: minmax(0, 1fr);
			gap: var(--space-lg);
		}
		/* Every step open, each with its own picture: no viewer beside them. */
		.path__window {
			grid-template-columns: minmax(0, 1fr);
		}
		.path__steps {
			border-right: 0;
		}
		.path__viewer {
			display: none;
		}
		.path__steps button {
			pointer-events: none;
			background: transparent;
			box-shadow: none;
			color: var(--color-ink);
		}
		.path__steps li + li {
			margin-top: var(--space-sm);
		}
		.body {
			display: block;
		}
		.inline {
			display: block;
			margin: var(--space-sm) 0 0;
			padding: var(--space-xs);
			border-radius: var(--radius-sm);
			background: var(--color-stage);
		}
		.inline.light {
			background: var(--color-light-table);
		}
	}
	@media (width < 40rem) {
		section,
		.facts {
			margin-top: var(--space-2xl);
		}
		.hero {
			margin-top: var(--space-lg);
		}
		.loop__steps > li.ends {
			grid-template-columns: minmax(0, 1fr);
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
