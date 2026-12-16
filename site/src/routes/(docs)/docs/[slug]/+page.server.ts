import { DOC_PAGES } from '#lib/docs-map.js';
import { renderDoc } from '#lib/server/docs.js';

export const entries = () => DOC_PAGES.map(({ slug }) => ({ slug }));

export const load = async ({ params, parent }) => {
	const { meta, doc } = await renderDoc(params.slug);
	// The pages before and after this one, in the order of the docs menu.
	const order = (await parent()).nav.flatMap((g) => g.items);
	const at = order.findIndex((l) => l.href === meta.href);
	return { meta, doc, prev: order[at - 1], next: order[at + 1] };
};
