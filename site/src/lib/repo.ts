// What the site says about the project, read from the repository's own files at build
// time, so that the site never disagrees with them. A file that no longer has the shape
// read here stops the build with the reason, rather than leaving a page empty.
import { readFileSync, readdirSync } from 'node:fs';
import path from 'node:path';

export const REPO = path.resolve(process.cwd(), '..');

const read = (file: string) => readFileSync(path.join(REPO, file), 'utf8');

function fail(file: string, what: string): never {
	throw new Error(`${file}: ${what}. site/src/lib/repo.ts reads it for the website.`);
}

/** The rows of the first Markdown table after `start` (a line matching it), cells trimmed. */
function tableAfter(file: string, text: string, start: RegExp): string[][] {
	const lines = text.split('\n');
	const at = lines.findIndex((l) => start.test(l));
	if (at < 0) fail(file, `no line matching ${start}`);
	const rows: string[][] = [];
	for (const line of lines.slice(at)) {
		if (line.startsWith('|')) {
			if (/^\|[\s|:-]+\|$/.test(line)) continue;
			rows.push(
				line
					.slice(1, -1)
					.split('|')
					.map((c) => c.trim()),
			);
		} else if (rows.length) break;
	}
	if (rows.length < 2) fail(file, `no table after ${start}`);
	return rows.slice(1);
}

/** Markdown inline text to plain text. */
export const plain = (md: string) =>
	md
		.replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
		.replace(/[*_`]/g, '')
		.trim();

export function version(): string {
	const m = read('Cargo.toml').match(/^version = "([^"]+)"/m);
	return m ? m[1] : fail('Cargo.toml', 'no version');
}

export type Proof = 'proven' | 'partial' | 'unproven';
export interface StatusRow {
	part: string;
	status: string;
	proof: Proof;
}

/** README.md "## Status": what has and hasn't been proven on the real scanner. */
export function status(): StatusRow[] {
	return tableAfter('README.md', read('README.md'), /^## Status/).map(([part, status]) => {
		const s = plain(status).toLowerCase();
		const proof: Proof = /not |never|untested|only in/.test(s)
			? /^(not|never|designed|written)/.test(s)
				? 'unproven'
				: 'partial'
			: 'proven';
		return { part: plain(part), status: plain(status), proof };
	});
}

export interface Format {
	name: string;
	label: string;
	film: '35mm' | '120';
	frameMm: number;
	heightMm: number;
	pitchMm: number;
}

/** src/formats.rs FORMATS: the frame sizes the scanner knows. */
export function formats(): Format[] {
	const labels: Record<string, string> = {
		'35mm': '35mm, 36 × 24',
		pano: '35mm panoramic',
		'6x45': '120, 6 × 4.5',
		'6x6': '120, 6 × 6',
		'6x7': '120, 6 × 7',
		'6x9': '120, 6 × 9',
	};
	const rows = [
		...read('src/formats.rs').matchAll(
			/format\("([^"]+)",\s*([\d.]+),\s*(\w+),\s*([\d.]+),\s*([\d.]+)\)/g,
		),
	];
	if (!rows.length) fail('src/formats.rs', 'no format("...") entries');
	return rows.map(([, name, pitch, transport, frame, height]) => ({
		name,
		label: labels[name] ?? name,
		film: transport === 'SPROCKET' ? '35mm' : '120',
		frameMm: Number(frame),
		heightMm: Number(height),
		pitchMm: Number(pitch),
	}));
}

export interface Part {
	file: string; // without .stl
	qty: string;
	notes: string;
	kit: 'Always' | '35mm' | '120';
	tested: boolean;
}

/** hardware/README.md "What to print": every STL, with its quantity and notes. */
export function parts(): Part[] {
	const file = 'hardware/README.md';
	const text = read(file);
	const kits = [
		{ kit: 'Always', start: /^\*\*Always/, tested: true },
		{ kit: '35mm', start: /^\*\*For 35mm/, tested: true },
		{ kit: '120', start: /^\*\*For 120/, tested: false },
	] as const;
	const out: Part[] = [];
	for (const { kit, start, tested } of kits) {
		for (const [files, qty, notes] of tableAfter(file, text, start)) {
			for (const name of files.matchAll(/`([^`]+)\.stl`/g)) {
				out.push({ file: name[1], qty: plain(qty), notes: plain(notes ?? ''), kit, tested });
			}
		}
	}
	const listed = new Set(out.map((p) => p.file));
	const stls = readdirSync(path.join(REPO, 'hardware/stl')).filter((f) => f.endsWith('.stl'));
	const unlisted = stls.filter((f) => !listed.has(f.replace(/\.stl$/, '')));
	if (unlisted.length)
		fail(file, `${unlisted.join(', ')} in hardware/stl/ but not in "What to print"`);
	return out;
}

/** A table of the build guide's "What you need", by its heading ("Electronics", "Camera side"). */
export function whatYouNeed(heading: string): string[][] {
	const file = 'docs/build-guide.md';
	return tableAfter(file, read(file), new RegExp(`^### ${heading}`)).map((row) => row.map(plain));
}

/** docs/installation.md: what to install on each system, and how far it has been tried. */
export function platforms(): { platform: string; install: string; status: string }[] {
	const file = 'docs/installation.md';
	return tableAfter(file, read(file), /^\| Platform/).map(([platform, install, status]) => ({
		platform: plain(platform),
		install: plain(install),
		status: plain(status),
	}));
}
