// `curl -fsSL https://scan.roll-note.com/install.sh | sh`: packaging/install.sh, as it is.
import { readFileSync } from 'node:fs';
import path from 'node:path';

import { REPO } from '#lib/server/repo.js';

export const prerender = true;

export const GET = () =>
	new Response(readFileSync(path.join(REPO, 'packaging/install.sh')), {
		headers: { 'content-type': 'text/plain; charset=utf-8' },
	});
