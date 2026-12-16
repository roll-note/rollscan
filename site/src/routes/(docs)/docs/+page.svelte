<script lang="ts">
	import Article from '#lib/components/Article.svelte';

	const groups = [
		{
			title: 'Get started',
			pages: [
				{
					title: 'Quick start',
					href: '/docs/quick-start/',
					text: 'Build, install, calibrate and scan, in the fewest steps.',
				},
			],
		},
		{
			title: 'Guides',
			pages: [
				{
					title: 'Build the scanner',
					href: '/docs/build-guide/',
					text: 'Parts, printing, assembly, wiring and flashing the Arduino.',
				},
				{
					title: 'Install the app',
					href: '/docs/installation/',
					text: 'On Linux, Windows and macOS, and updating it.',
				},
				{
					title: 'Scan a roll',
					href: '/docs/using-the-app/',
					text: 'The camera, the film, calibration and the scan.',
				},
				{
					title: 'Convert negatives',
					href: '/docs/negative-conversion/',
					text: 'From the scan’s RAW files to positives, TIFF or JPEG.',
				},
				{
					title: 'Fix a problem',
					href: '/docs/troubleshooting/',
					text: 'Scanner, camera, calibration, scan and app problems, one by one.',
				},
				{
					title: 'Print the parts',
					href: '/docs/printed-parts/',
					text: 'Which STL files to print for each film, and how.',
				},
				{
					title: 'Parts in 3D',
					href: '/hardware/',
					text: 'Every part in your browser, with its files.',
				},
			],
		},
		{
			title: 'In depth',
			pages: [
				{
					title: 'The scanner',
					href: '/docs/scanner-in-depth/',
					text: 'The parts more closely, arduino-cli, adjusting the servo.',
				},
				{
					title: 'The app',
					href: '/docs/app-in-depth/',
					text: 'Every setting and control, calibrating, RollNote, the shortcuts.',
				},
				{
					title: 'Installing',
					href: '/docs/installing-in-depth/',
					text: 'One command, the camera on macOS and Windows, updating, building it yourself.',
				},
				{
					title: 'How scanning works',
					href: '/docs/how-it-works/',
					text: 'Film transport, finding the frame, centering, safety nets.',
				},
				{
					title: 'How Convert works',
					href: '/docs/how-convert-works/',
					text: 'From a RAW negative to a positive, step by step.',
				},
				{
					title: 'Frame detection',
					href: '/docs/frame-detection/',
					text: 'From a photo to an offset in motor steps.',
				},
				{
					title: 'The command line',
					href: '/docs/command-line/',
					text: 'Everything the buttons do, as the rollscan command.',
				},
			],
		},
		{
			title: 'The project',
			pages: [
				{
					title: 'Status and roadmap',
					href: '/status/',
					text: 'What runs on the real scanner, and what is planned.',
				},
				{
					title: 'Contribute',
					href: '/docs/contributing/',
					text: 'Build reports, development, and changing the printed parts.',
				},
			],
		},
	];
</script>

<Article
	title="Documentation"
	description="How to build the Rollscan film scanner, install its app, scan a roll and turn the negatives into positives, and how it all works underneath."
	wide
>
	{#snippet lede()}
		<p>
			New to Rollscan? The <a href="/docs/quick-start/">quick start</a> goes from a pile of parts to a
			scanned roll on one page. The guides say more about each step; the pages in depth say why, and everything
			else.
		</p>
	{/snippet}

	{#each groups as g (g.title)}
		{@const id = g.title.toLowerCase().replaceAll(' ', '-')}
		<section aria-labelledby={id}>
			<h2 {id}>{g.title}</h2>
			<ul>
				{#each g.pages as p (p.href)}
					<li>
						<a href={p.href}>
							<strong>{p.title}</strong>
							<span>{p.text}</span>
						</a>
					</li>
				{/each}
			</ul>
		</section>
	{/each}
</Article>

<style>
	section + section {
		margin-top: var(--space-xl);
	}
	h2 {
		padding-bottom: var(--space-xs);
		border-bottom: 1px solid var(--color-rule-2);
		font-size: var(--text-lg);
	}
	/* Two columns of rows, each a page: its name, and what it is for. */
	ul {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 20rem), 1fr));
		column-gap: var(--space-lg);
		margin: 0;
		padding: 0;
		list-style: none;
	}
	li {
		border-bottom: 1px solid var(--color-rule-2);
	}
	li a {
		display: grid;
		align-content: start;
		gap: var(--space-3xs);
		height: 100%;
		padding: var(--space-sm) var(--space-xs);
		margin-inline: calc(-1 * var(--space-xs));
		border-radius: var(--radius-sm);
		color: var(--color-ink-2);
		font-size: var(--text-sm);
		text-decoration: none;
	}
	li a:hover {
		background: var(--color-paper-3);
		color: var(--color-ink-2);
	}
	strong {
		color: var(--color-ink);
		font-size: var(--text-md);
		font-weight: 600;
	}
</style>
