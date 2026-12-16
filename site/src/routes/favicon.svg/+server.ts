// The app's icon (icons/icon.svg).
import { readFileSync } from 'node:fs';
import path from 'node:path';

import { REPO } from '#lib/server/repo.js';

export const prerender = true;

export const GET = () =>
	new Response(readFileSync(path.join(REPO, 'icons/icon.svg')), {
		headers: { 'content-type': 'image/svg+xml' },
	});
