<script lang="ts">
	import Meta from '#lib/components/Meta.svelte';
	import { REPO_URL } from '#lib/docs-map.js';
</script>

<Meta
	title="Privacy"
	description="What the Rollscan website counts and logs, and what the app sends."
/>

<article class="wrap prose" data-pagefind-body>
	<h1>Privacy</h1>
	<p>
		Everything below runs on the project’s own servers. Nothing is sold or shared, and there are no
		ads, no cookies and no third-party trackers.
	</p>

	<h2 id="visits">Visits</h2>
	<p>
		A self-hosted <a href="https://umami.is/">Umami</a> counts the pages visited and a few clicks: the
		download buttons and the buttons that copy a command. For each visit it keeps the page, the page you
		came from, your browser, system and type of device, and the country and city your address points to.
		It sets no cookie, does not keep your IP address and does not follow you across sites. An ad blocker
		that stops it changes nothing on the site.
	</p>

	<h2 id="logs">Server logs</h2>
	<p>
		Like any web server, this one notes each request it answers: the page, the time, the browser’s
		name and the address it came from. The logs are used to keep the site running and to count
		downloads, and are deleted after 30 days.
	</p>

	<h2 id="downloads">Downloads and the app</h2>
	<p>
		The files download from the project’s Forgejo, which logs requests too. The Rollscan app asks
		Forgejo for the latest release each time it opens, to say when a newer version is out, and sends
		nothing else: no analytics, no reports, no scans.
	</p>

	<p>Questions: <a href={`${REPO_URL}/issues`}>open an issue</a>.</p>
</article>

<style>
	article {
		max-width: var(--measure);
		padding-block: var(--space-2xl);
	}
	h1 {
		font-size: var(--text-2xl);
	}
</style>
