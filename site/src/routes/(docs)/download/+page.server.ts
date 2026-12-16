import { REPO_URL, SITE_URL } from '#lib/docs-map.js';
import { fileSize } from '#lib/format.js';
import { downloadable, releases, type Asset } from '#lib/server/forgejo.js';
import { highlightHtml } from '#lib/server/markdown.js';
import { platforms } from '#lib/server/repo.js';

export interface Action {
	label: string;
	href: string;
	file?: Asset;
	primary: boolean;
}

export interface System {
	id: string;
	name: string;
	status: { text: string; proof: string };
	note: string;
	action: Action;
	/** The one command that installs it, coloured. */
	command?: string;
	docs: string;
}

/** The platform's line of the table in docs/installation.md, and how far it was tried. */
function status(name: string) {
	const text = platforms().find((p) => p.platform.startsWith(name))?.status ?? '';
	const proof = /^(untested|never|not)/i.test(text)
		? 'unproven'
		: /with the scanner/i.test(text) && !/not yet used/i.test(text)
			? 'proven'
			: 'partial';
	return { text, proof };
}

export const load = async () => {
	const all = await releases();
	const [latest, ...older] = await downloadable();
	if (!latest)
		throw new Error('No Forgejo release, other than a pre-release, has any file to download.');
	const asset = (test: RegExp) => latest.assets.find((a) => test.test(a.name));
	const deb = asset(/\.deb$/);
	const appImage = asset(/\.AppImage$/);
	const dmg = asset(/\.dmg$/);
	const exe = asset(/-setup\.exe$/);
	// No installer in this release: the newest release that has one is still worth offering.
	const olderExe = exe
		? undefined
		: older
				.map((r) => ({ tag: r.tag, file: r.assets.find((a) => /-setup\.exe$/.test(a.name)) }))
				.find((r) => r.file);

	/** The file of this release is the page's main action; an older one is offered more quietly. */
	const download = (label: string, file: Asset, primary = true): Action => ({
		label: `Download ${label}, ${fileSize(file.size)}`,
		href: file.url,
		file,
		primary,
	});
	const fromSource: Action = {
		label: 'Build it from source',
		href: '/docs/installing-in-depth/#building-it-yourself',
		primary: false,
	};

	// The install scripts (packaging/install.sh, packaging/windows/install.ps1), served at the
	// site's root: they find the newest release with a file for the system themselves.
	const installSh = await highlightHtml(`curl -fsSL ${SITE_URL}/install.sh | sh`, 'sh');
	const installPs1 = await highlightHtml(`irm ${SITE_URL}/install.ps1 | iex`, 'powershell');

	const systems: System[] = [
		{
			id: 'debian',
			name: 'Debian and Ubuntu',
			status: status('Debian'),
			note: 'Also installs gphoto2 and gives you the Arduino’s serial port.',
			action: deb ? download('.deb', deb) : fromSource,
			command: deb && installSh,
			docs: '/docs/installation/#debian-and-ubuntu',
		},
		{
			id: 'linux',
			name: 'Other Linux',
			status: status('Other Linux'),
			note: 'Install gphoto2 and the serial port rule first, or let the command do it.',
			action: appImage ? download('AppImage', appImage) : fromSource,
			command: appImage && installSh,
			docs: '/docs/installation/#other-linux-appimage',
		},
		{
			id: 'windows',
			name: 'Windows',
			status: status('Windows'),
			note: exe
				? 'gphoto2 comes with the installer. The one command is untested on Windows.'
				: olderExe
					? `${latest.tag} has no Windows installer: this one is from ${olderExe.tag}.`
					: `${latest.tag} has no Windows installer: build it yourself on Windows.`,
			action: exe
				? download('.exe', exe)
				: olderExe?.file
					? download(`${olderExe.tag} .exe`, olderExe.file, false)
					: fromSource,
			command: exe || olderExe ? installPs1 : undefined,
			docs: '/docs/installation/#windows',
		},
		{
			id: 'macos',
			name: 'macOS',
			status: status('macOS'),
			note: dmg
				? 'Install gphoto2 with Homebrew first, or let the command do it. The command is untested on a Mac.'
				: 'No Mac build is published yet: the command builds the app on your Mac. Untested on a Mac.',
			action: dmg ? download('.dmg', dmg) : fromSource,
			command: installSh,
			docs: '/docs/installation/#macos',
		},
	];

	return {
		latest: { tag: latest.tag, date: latest.date },
		systems,
		source: await highlightHtml(
			`git clone ${REPO_URL}.git\ncd rollscan\ncargo install cargo-packager --locked\ncargo packager --release`,
			'sh',
		),
		older: all.filter((r) => r.tag !== latest.tag).map((r) => ({ tag: r.tag, url: r.url })),
	};
};
