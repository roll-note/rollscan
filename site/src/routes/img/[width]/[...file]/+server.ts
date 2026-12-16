// A picture from the repository at one width, as WebP (src/lib/server/images.ts). The build
// writes each one the pages link to.
import { error } from '@sveltejs/kit';
import path from 'node:path';
import sharp from 'sharp';

import { servable } from '#lib/server/images.js';
import { REPO } from '#lib/server/repo.js';

export const prerender = true;

export const GET = async ({ params }) => {
	const file = params.file.replace(/\.webp$/, '');
	const width = Number(params.width);
	if (!servable(file) || !Number.isInteger(width) || width < 1 || width > 2000) error(404);
	const body = await sharp(path.join(REPO, file))
		.resize({ width, withoutEnlargement: true })
		.webp({ quality: 82 })
		.toBuffer();
	return new Response(new Uint8Array(body), { headers: { 'content-type': 'image/webp' } });
};
