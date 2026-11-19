// Pictures from the repository (docs/images, hardware/images), for Astro to resize. A page
// that asks for one that is not there stops the build, naming it.
import type { ImageMetadata } from 'astro';

const files = import.meta.glob<{ default: ImageMetadata }>(
	['../../../docs/images/*.png', '../../../hardware/images/*.png'],
	{ eager: true },
);

/** `name` is the path from the repository root, as in "docs/images/app.png". */
export function repoImage(name: string): ImageMetadata {
	const file = files[`../../../${name}`];
	if (!file) throw new Error(`The website shows ${name}, which is not in the repository.`);
	return file.default;
}
