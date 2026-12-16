// `irm https://scan.roll-note.com/install.ps1 | iex`: packaging/windows/install.ps1, as it is.
import { readFileSync } from 'node:fs';
import path from 'node:path';

import { REPO } from '#lib/server/repo.js';

export const prerender = true;

export const GET = () =>
	new Response(readFileSync(path.join(REPO, 'packaging/windows/install.ps1')), {
		headers: { 'content-type': 'text/plain; charset=utf-8' },
	});
