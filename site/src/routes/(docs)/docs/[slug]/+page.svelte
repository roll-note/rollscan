<script lang="ts">
	import Article from '#lib/components/Article.svelte';
	import { copyButtons } from '#lib/copy.js';

	let { data } = $props();
</script>

<Article
	title={data.meta.title}
	description={data.doc.description}
	toc={data.doc.headings}
	editUrl={data.meta.editUrl}
	prev={data.prev}
	next={data.next}
>
	<div class="prose" {@attach copyButtons(data.doc.html)}>
		{@html data.doc.html}
	</div>
</Article>
