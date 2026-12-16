// The printed parts' STL files, for the 3D views and the download links of the parts page.
import { error } from '@sveltejs/kit';
import { readFileSync, readdirSync } from 'node:fs';
import path from 'node:path';

import { REPO } from '#lib/server/repo.js';

export const prerender = true;

const DIR = path.join(REPO, 'hardware/stl');

export const entries = () => readdirSync(DIR).map((file) => ({ file }));

export const GET = ({ params }) => {
	if (!readdirSync(DIR).includes(params.file)) error(404);
	return new Response(readFileSync(path.join(DIR, params.file)), {
		headers: { 'content-type': 'model/stl' },
	});
};
