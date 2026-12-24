import { REPO_URL } from '#lib/docs-map.js';
import { picture } from '#lib/server/images.js';
import { parts } from '#lib/server/repo.js';

// The colours of the renders in hardware/images: grey base, teal insert, blue frame, roller
// and leaf springs.
const colour = (file: string) =>
	file.startsWith('insert') ? '#2b8a87' : /^(frame|roller|leaf)/.test(file) ? '#3a5ba8' : '#8a8f9c';

const names: Record<string, string> = {
	deck: 'Deck',
	leg: 'Leg',
	insert_35mm: 'Insert, 35mm',
	roller_35mm: 'Sprocket, 35mm',
	frame_35mm_standard: 'Pressure frame, 36 × 24',
	frame_35mm_panoramic: 'Pressure frame, panoramic',
	insert_120: 'Insert, 120',
	roller_120: 'O-ring roller, 120',
	leaf_120_oring2: 'Leaf spring, 120, for 2 mm O-rings',
	leaf_120_oring2_5: 'Leaf spring, 120, for 2.5 mm O-rings',
	frame_120_6x45: 'Pressure frame, 6 × 4.5',
	frame_120_6x6: 'Pressure frame, 6 × 6',
	frame_120_6x7: 'Pressure frame, 6 × 7',
	frame_120_6x9: 'Pressure frame, 6 × 9',
};

// hardware/README.md says "1", "2", "optional" or "1 each needed" (one frame per size).
const quantity = (qty: string) =>
	/^\d+$/.test(qty) ? `Print ${qty}` : /each/.test(qty) ? 'As needed' : 'Optional';

const kits = [
	{
		kit: 'Always',
		title: 'Base',
		note: 'Print once, for every film. This sloped deck is not printed yet: the deck before it was, and the legs.',
		proof: 'Deck not printed yet',
	},
	{ kit: '35mm', title: '35mm kit', note: '', proof: 'Printed and tested' },
	{
		kit: '120',
		title: '120 kit',
		note: 'Tested with 10 × 2 mm O-rings and their leaf springs. The leaf springs for 2.5 mm O-rings are not printed yet: tell us how they work.',
		proof: 'Printed and tested',
	},
] as const;

export const load = async () => {
	const list = await Promise.all(
		parts().map(async (p) => ({
			...p,
			name: names[p.file] ?? p.file,
			kitTitle: kits.find((k) => k.kit === p.kit)!.title,
			quantity: quantity(p.qty),
			stl: `/repo/hardware/stl/${p.file}.stl`,
			step: `${REPO_URL}/raw/branch/main/hardware/step/${p.file}.step`,
			render: await picture(`hardware/images/part_${p.file}.png`),
			colour: colour(p.file),
		})),
	);
	return {
		kits: kits.map((k) => ({ ...k, parts: list.filter((p) => p.kit === k.kit) })),
		assembly: await picture('hardware/images/assembly_35mm_standard.png'),
	};
};
