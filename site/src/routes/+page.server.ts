import { downloadable } from '#lib/server/forgejo.js';
import { picture } from '#lib/server/images.js';
import { formats, status, type Format } from '#lib/server/repo.js';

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

	const rows = status();
	const named = (proof: string) => [
		...new Set(
			rows
				.filter((r) => r.proof === proof)
				.map(
					(r) => short.find(([re]) => re.test(r.part))?.[1] ?? r.part.replace(/\s*\([^)]*\)/g, ''),
				),
		),
	];
	const levels = [
		{ proof: 'proven', label: 'Proven' },
		{ proof: 'partial', label: 'Partly proven' },
		{ proof: 'unproven', label: 'Not proven yet' },
	]
		.map((l) => ({ ...l, items: named(l.proof) }))
		.filter((l) => l.items.length);

	const films = ['35mm', '120'].map((film) => ({
		film,
		sizes: formats()
			.filter((f) => f.film === film)
			.map(size),
	}));

	const steps = [
		{
			title: 'Print the parts',
			text: 'A deck and two legs, plus a kit for your film width. Every part comes from one parametric CadQuery script.',
			links: [
				{ label: 'The parts in 3D', href: '/hardware/' },
				{ label: 'Printing notes', href: '/docs/printed-parts/' },
			],
			image: 'hardware/images/assembly_35mm_panoramic.png',
			alt: 'Render of the scanner set up for 35mm panoramic: the deck on two legs, the film insert, the wide pressure frame and the sprocket.',
			light: true,
		},
		{
			title: 'Wire it and flash the Arduino',
			text: 'An Arduino Uno, a stepper, a servo and three buttons, joined with jumper wires. No soldering.',
			links: [{ label: 'Wiring and flashing', href: '/docs/build-guide/#wire-the-electronics' }],
			image: 'hardware/images/wiring.png',
			alt: 'Wiring diagram: the stepper board on D4 to D7, the servo on D9, the three buttons on D10 to D12 of an Arduino Uno.',
			light: true,
		},
		{
			title: 'Install the app',
			text: 'One command installs it on Linux, macOS or Windows. One window then sets up, calibrates, scans and converts, with your camera’s live view.',
			links: [
				{ label: `Download ${v}`, href: '/download/' },
				{ label: 'Installation', href: '/docs/installation/' },
			],
			image: 'docs/images/app.png',
			alt: 'The Rollscan window: film settings on the left, the live view in the middle, the scan on the right.',
			light: false,
		},
		{
			title: 'Calibrate for your film',
			text: 'Show it a blank frame, then one with a picture. It measures your film and the motor, once per film.',
			links: [{ label: 'Calibrating', href: '/docs/using-the-app/#calibrate' }],
			image: 'docs/images/app-calibrate-base.png',
			alt: 'The first step of the calibration: measure a blank frame, or a gap drawn on the live view.',
			light: false,
		},
		{
			title: 'Scan the roll',
			text: 'Set the number of frames and press Start scan. If a frame can’t be found, the scan pauses and asks you. With a RollNote key, each picture goes to its frame of your shoot.',
			links: [
				{ label: 'Scan a roll', href: '/docs/using-the-app/' },
				{ label: 'Sending to RollNote', href: '/docs/app-in-depth/#send-to-rollnote' },
			],
			image: 'docs/images/app-scan.png',
			alt: 'A scan in progress: the frame counter on the right, each saved frame in the activity log.',
			light: false,
		},
		{
			title: 'Turn negatives into positives',
			text: 'Draw the film’s base and the frame, and Convert turns each RAW file into a positive, colour or black and white. Pick the black and white points on the picture or adjust by hand, then save TIFF or JPEG, or send them to RollNote. It is a beta.',
			links: [{ label: 'Negative conversion', href: '/docs/negative-conversion/' }],
			image: 'docs/images/app-convert-adjust.png',
			alt: 'A black and white negative of a radio telescope, converted to a positive in the Convert tab: its white point picked on the picture, warmer mid-tones, cropped to the frame.',
			light: false,
		},
	];

	return {
		v,
		levels,
		films,
		steps: await Promise.all(steps.map(async (s) => ({ ...s, picture: await picture(s.image) }))),
		assembly: await picture('hardware/images/assembly_35mm_standard.png'),
	};
};
