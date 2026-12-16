import { downloadable } from '#lib/server/forgejo.js';
import { picture } from '#lib/server/images.js';
import { formats, parts, status, type Format } from '#lib/server/repo.js';

// README.md's Status table, one line per proof level. Each row gets a short name; a row added
// to the table shows under its own name until it is given one here.
const short: [RegExp, string][] = [
	[/^Deck, legs|^Electronics/, 'the 35mm scanner'],
	[/^Camera control|^Live view/, 'camera control on a Fujifilm X‑T5'],
	[/^Centering|^The film's base|^Frame detection/, 'centering'],
	[/^Linux packages/, 'the Linux packages'],
	[/^A full roll/, 'a whole roll in one go'],
	[/^The app/, 'the app'],
	[/^Windows installer/, 'the Windows installer'],
	[/^120 parts/, 'the 120 kit'],
	[/^macOS app/, 'the macOS app'],
	[/^Install command on Linux/, 'the install command on Linux'],
	[/^Install command on macOS/, 'the install command on macOS'],
	[/^Install command on Windows/, 'the install command on Windows'],
];

// src/formats.rs, by film width: both are printed and tested.
const size = (f: Format) =>
	f.film === '120'
		? f.label.replace(/^120, /, '')
		: `${f.name === 'pano' ? 'panoramic ' : ''}${f.frameMm}\u00a0×\u00a0${f.heightMm}\u00a0mm`;

export const load = async () => {
	// The version the download page offers, not Cargo.toml's: most releases, and every
	// pre-release, have no files to download.
	const [offered] = await downloadable();
	if (!offered)
		throw new Error('No Forgejo release, other than a pre-release, has any file to download.');
	const v = offered.tag.replace(/^v/, '');

	// Several rows can share a short name ("the 35mm scanner": the printed parts and the
	// electronics). The name shows once, at the best level any of its rows reached: a row's
	// caveat (the 35mm bed with locking ears, not printed yet) stays on the status page.
	const order = ['proven', 'partial', 'unproven'] as const;
	const best = new Map<string, (typeof order)[number]>();
	for (const r of status()) {
		const name = short.find(([re]) => re.test(r.part))?.[1] ?? r.part.replace(/\s*\([^)]*\)/g, '');
		const was = best.get(name);
		if (!was || order.indexOf(r.proof) < order.indexOf(was)) best.set(name, r.proof);
	}
	const levels = [
		{ proof: 'proven', label: 'Proven' },
		{ proof: 'partial', label: 'Partly proven' },
		{ proof: 'unproven', label: 'Not proven yet' },
	]
		.map((l) => ({ ...l, items: [...best].filter(([, p]) => p === l.proof).map(([n]) => n) }))
		.filter((l) => l.items.length);

	const films = ['35mm', '120'].map((film) => ({
		film,
		sizes: formats()
			.filter((f) => f.film === film)
			.map(size),
	}));

	// The build, in order, as the build guide has it.
	const build = [
		{
			title: 'Print the parts.',
			text: 'A deck and two legs, plus a kit for your film width. Every part comes from one parametric CadQuery script.',
			links: [
				{ label: 'The parts in 3D', href: '/hardware/' },
				{ label: 'Printing notes', href: '/docs/printed-parts/' },
			],
		},
		{
			title: 'Wire it. No soldering.',
			text: 'An Arduino Uno, a stepper, a servo and three buttons, joined with jumper wires. Then flash the Arduino.',
			links: [{ label: 'Wiring and flashing', href: '/docs/build-guide/#wire-the-electronics' }],
		},
		{
			title: 'Install the app.',
			text: 'One command installs it on Linux, macOS or Windows. It drives your camera over USB and shows its live view.',
			links: [
				{ label: `Download ${v}`, href: '/download/' },
				{ label: 'Installation', href: '/docs/installation/' },
			],
		},
		{
			title: 'Calibrate, once per film.',
			text: 'Show it a blank frame, then one with a picture. It measures your film and the motor.',
			links: [{ label: 'Calibrating', href: '/docs/using-the-app/#calibrate' }],
		},
		{
			title: 'Press Start scan.',
			text: 'Set the number of frames and let it run. If a frame can’t be found, the scan pauses and asks you. With a RollNote key, each picture goes to its frame of your shoot.',
			links: [
				{ label: 'Scan a roll', href: '/docs/using-the-app/' },
				{ label: 'Sending to RollNote', href: '/docs/app-in-depth/#send-to-rollnote' },
			],
		},
	];

	// The app's window, one tab per part of the work.
	const screens = [
		{
			label: 'Scan',
			text: 'Film on the left, the camera’s live view in the middle with what the detector found, the roll on the right as it fills.',
			image: 'docs/images/app-scan.png',
			alt: 'A scan in progress: the live view with the gaps between frames outlined, the frame counter on the right, each saved frame in the activity log.',
		},
		{
			label: 'Calibrate',
			text: 'Two steps, once per film: a blank frame for the film’s base, then a frame with a picture for its size and the motor.',
			image: 'docs/images/app-calibrate-frame.png',
			alt: 'The second step of the calibration: a frame with a picture on the live view, its edges found.',
		},
		{
			label: 'Convert',
			text: 'The negatives in a strip, the picture large, the adjustments beside it, as photo editors lay them out. Save TIFF or JPEG, or send to RollNote.',
			image: 'docs/images/app-convert-adjust.png',
			alt: 'The Convert tab: a black and white negative of a radio telescope, converted to a positive, with its tone and colour adjustments.',
		},
	];

	return {
		v,
		levels,
		films,
		build,
		facts: {
			sizes: formats().length,
			parts: new Set(parts().map((p) => p.file)).size,
		},
		screens: await Promise.all(
			screens.map(async (s) => ({ ...s, picture: await picture(s.image) })),
		),
		// The photo inside the Convert screenshot, inside its green frame.
		photo: await picture('docs/images/app-convert-alone.png', {
			left: 210,
			top: 72,
			width: 1186,
			height: 747,
		}),
		assembly: await picture('hardware/images/assembly_35mm_standard.png'),
	};
};
