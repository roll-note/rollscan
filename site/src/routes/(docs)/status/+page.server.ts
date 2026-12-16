import { openIssues } from '#lib/server/forgejo.js';
import { status } from '#lib/server/repo.js';

export const load = async () => ({ rows: status(), issues: await openIssues() });
