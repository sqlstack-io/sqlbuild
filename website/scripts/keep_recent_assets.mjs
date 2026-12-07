// Carries the content-hashed asset files of recent deploys into this one.
//
// GitHub Pages serves only the files of the latest deploy, and browsers may keep a page's HTML for
// ten minutes. A page cached before a deploy would then ask for scripts and stylesheets the deploy
// removed, and render blank or unstyled. Hashed file names never clash, so this deploy also
// publishes every hashed file a deploy of the last few days included.
//
// node scripts/keep_recent_assets.mjs --site dist --previous <dir> --out <dir> --dirs _astro
//
// <previous> is the --out of the last deploy and may be missing. <out> receives every file this
// deploy publishes from --dirs, with manifest.json mapping each path to the last time a deploy
// included it. Files dropped first: those no deploy included within --days, then the oldest, once
// the earlier files would exceed --max-mb.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

const DAY_MS = 24 * 60 * 60 * 1000;

function listFiles(root, dir) {
	const base = path.join(root, dir);
	if (!fs.existsSync(base)) return [];
	return fs
		.readdirSync(base, { recursive: true, withFileTypes: true })
		.filter((entry) => entry.isFile())
		.map((entry) => path.relative(root, path.join(entry.parentPath, entry.name)).split(path.sep).join('/'));
}

function copy(fromRoot, toRoot, file) {
	const to = path.join(toRoot, file);
	fs.mkdirSync(path.dirname(to), { recursive: true });
	fs.copyFileSync(path.join(fromRoot, file), to);
}

export function keepRecentAssets({ site, previous, out, dirs, days = 7, maxBytes = 300 * 2 ** 20, now = new Date() }) {
	const current = new Set(dirs.flatMap((dir) => listFiles(site, dir)));
	const manifestPath = path.join(previous, 'manifest.json');
	const lastSeen = fs.existsSync(manifestPath) ? JSON.parse(fs.readFileSync(manifestPath, 'utf8')).files : {};
	const cutoff = now.getTime() - days * DAY_MS;

	const earlier = Object.entries(lastSeen)
		.filter(([file]) => !current.has(file))
		.filter(([file]) => dirs.some((dir) => file.startsWith(`${dir}/`)) && !file.split('/').includes('..'))
		.filter(([file]) => fs.existsSync(path.join(previous, file)))
		.sort(([, a], [, b]) => Date.parse(b) - Date.parse(a));

	const kept = [];
	let keptBytes = 0;
	let expired = 0;
	let overBudget = 0;
	for (const [file, seen] of earlier) {
		const size = fs.statSync(path.join(previous, file)).size;
		if (!(Date.parse(seen) >= cutoff)) expired += 1;
		else if (overBudget > 0 || keptBytes + size > maxBytes) overBudget += 1;
		else {
			kept.push([file, seen]);
			keptBytes += size;
		}
	}

	fs.rmSync(out, { recursive: true, force: true });
	const files = {};
	for (const file of current) {
		copy(site, out, file);
		files[file] = now.toISOString();
	}
	for (const [file, seen] of kept) {
		copy(previous, site, file);
		copy(previous, out, file);
		files[file] = seen;
	}
	fs.writeFileSync(path.join(out, 'manifest.json'), `${JSON.stringify({ files }, null, '\t')}\n`);
	return { current: current.size, kept: kept.length, keptBytes, expired, overBudget };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
	const { values } = parseArgs({
		options: {
			site: { type: 'string' },
			previous: { type: 'string' },
			out: { type: 'string' },
			dirs: { type: 'string' },
			days: { type: 'string', default: '7' },
			'max-mb': { type: 'string', default: '300' },
		},
	});
	const result = keepRecentAssets({
		site: values.site,
		previous: values.previous,
		out: values.out,
		dirs: values.dirs.split(','),
		days: Number(values.days),
		maxBytes: Number(values['max-mb']) * 2 ** 20,
	});
	const mb = (result.keptBytes / 2 ** 20).toFixed(1);
	console.log(
		`Publishing ${result.kept} asset files (${mb} MB) from earlier deploys alongside this deploy's ${result.current}; ` +
			`dropped ${result.expired} older than ${values.days} days and ${result.overBudget} over ${values['max-mb']} MB.`,
	);
}
