import { releases } from '#lib/server/forgejo.js';

export const load = async () => ({ releases: await releases() });
