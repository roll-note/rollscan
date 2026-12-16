// Pictures from the repository (docs/images, hardware/images), served at a few widths as
// WebP by src/routes/img/[width]/[...file]/+server.ts. The pages name the original file; the
// build follows the srcset links and writes each size once. A picture that is not in the
// repository stops the build, naming it.
import { existsSync } from 'node:fs';
import path from 'node:path';
import sharp from 'sharp';

import { REPO } from './repo';

const FOLDERS = ['docs/images/', 'hardware/images/'];
const WIDTHS = [480, 960, 1440];

export interface Picture {
	src: string;
	srcset: string;
	width: number;
	height: number;
}

/** Whether `file` (from the repository root) is a picture the site may serve. */
export function servable(file: string): boolean {
	return (
		FOLDERS.some((f) => file.startsWith(f)) &&
		!file.split('/').includes('..') &&
		/\.(png|jpe?g)$/i.test(file) &&
		existsSync(path.join(REPO, file))
	);
}

/** The URL of `file` at `width` pixels wide. */
export const sized = (file: string, width: number) => `/img/${width}/${file}.webp`;

const sizes = new Map<string, Promise<{ width: number; height: number }>>();

/** `file` is the path from the repository root, as in "docs/images/app.png". */
export async function picture(file: string): Promise<Picture> {
	if (!servable(file))
		throw new Error(`The website shows ${file}, which is not in the repository.`);
	let size = sizes.get(file);
	if (!size) {
		size = sharp(path.join(REPO, file))
			.metadata()
			.then(({ width, height }) => ({ width, height }));
		sizes.set(file, size);
	}
	const { width, height } = await size;
	// No size wider than the picture itself: the largest one is the picture as it is.
	const widths = [
		...new Set([...WIDTHS.filter((w) => w < width), Math.min(width, WIDTHS.at(-1)!)]),
	];
	return {
		src: sized(file, widths[Math.min(1, widths.length - 1)]),
		srcset: widths.map((w) => `${sized(file, w)} ${w}w`).join(', '),
		width,
		height,
	};
}
