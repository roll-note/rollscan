// A picture from the repository, or a part of it, at one width, as WebP
// (src/lib/server/images.ts). The build writes each one the pages link to.
import { error } from '@sveltejs/kit';
import path from 'node:path';
import sharp from 'sharp';

import { parseCrop, servable } from '#lib/server/images.js';
import { REPO } from '#lib/server/repo.js';

export const prerender = true;

export const GET = async ({ params }) => {
	const [crop, file] = parseCrop(params.file.replace(/\.webp$/, ''));
	const width = Number(params.width);
	if (!servable(file) || !Number.isInteger(width) || width < 1 || width > 2000) error(404);
	const image = sharp(path.join(REPO, file));
	if (crop) image.extract(crop);
	const body = await image
		.resize({ width, withoutEnlargement: true })
		.webp({ quality: 82 })
		.toBuffer();
	return new Response(new Uint8Array(body), { headers: { 'content-type': 'image/webp' } });
};
