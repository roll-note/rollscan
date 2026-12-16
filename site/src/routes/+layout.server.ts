import { version } from '#lib/server/repo.js';

export const load = () => ({ version: version() });
