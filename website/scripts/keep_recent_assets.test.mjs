import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { keepRecentAssets } from './keep_recent_assets.mjs';

const NOW = new Date('2026-12-07T12:00:00Z');
const hoursAgo = (hours) => new Date(NOW.getTime() - hours * 3600 * 1000).toISOString();

function tree(files) {
	const root = fs.mkdtempSync(path.join(os.tmpdir(), 'assets-'));
	for (const [file, body] of Object.entries(files)) {
		fs.mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
		fs.writeFileSync(path.join(root, file), body);
	}
	return root;
}

function history(seen, bodies) {
	return tree({ ...bodies, 'manifest.json': JSON.stringify({ files: seen }) });
}

const manifest = (out) => JSON.parse(fs.readFileSync(path.join(out, 'manifest.json'), 'utf8')).files;

test('publishes earlier assets from the last week and records when each was last deployed', () => {
	const site = tree({ '_astro/new.css': 'new', '_astro/shared.js': 'shared', 'index.html': '<html>' });
	const previous = history(
		{
			'_astro/recent.css': hoursAgo(48),
			'_astro/stale.css': hoursAgo(8 * 24),
			'_astro/garbled.css': 'not a date',
			'_astro/shared.js': hoursAgo(1),
			'fonts/old.woff2': hoursAgo(1),
		},
		{ '_astro/recent.css': 'recent', '_astro/stale.css': 'stale', '_astro/garbled.css': 'garbled', '_astro/shared.js': 'old', 'fonts/old.woff2': 'font' },
	);
	const out = path.join(tree({}), 'history');

	keepRecentAssets({ site, previous, out, dirs: ['_astro'], now: NOW });

	assert.equal(fs.readFileSync(path.join(site, '_astro/recent.css'), 'utf8'), 'recent');
	assert.equal(fs.existsSync(path.join(site, '_astro/stale.css')), false);
	assert.equal(fs.existsSync(path.join(site, '_astro/garbled.css')), false);
	assert.equal(fs.existsSync(path.join(site, 'fonts/old.woff2')), false);
	assert.equal(fs.readFileSync(path.join(site, '_astro/shared.js'), 'utf8'), 'shared');
	assert.deepEqual(manifest(out), {
		'_astro/new.css': NOW.toISOString(),
		'_astro/shared.js': NOW.toISOString(),
		'_astro/recent.css': hoursAgo(48),
	});
	assert.equal(fs.readFileSync(path.join(out, '_astro/recent.css'), 'utf8'), 'recent');
});

test('drops the oldest earlier assets first once the size budget is reached', () => {
	const site = tree({ '_astro/current.js': 'c' });
	const previous = history(
		{ '_astro/oldest.js': hoursAgo(3), '_astro/middle.js': hoursAgo(2), '_astro/newest.js': hoursAgo(1) },
		{ '_astro/oldest.js': 'x'.repeat(10), '_astro/middle.js': 'x'.repeat(10), '_astro/newest.js': 'x'.repeat(10) },
	);
	const out = path.join(tree({}), 'history');

	const result = keepRecentAssets({ site, previous, out, dirs: ['_astro'], maxBytes: 25, now: NOW });

	assert.deepEqual(Object.keys(manifest(out)).sort(), ['_astro/current.js', '_astro/middle.js', '_astro/newest.js']);
	assert.equal(fs.existsSync(path.join(site, '_astro/oldest.js')), false);
	assert.equal(result.overBudget, 1);
});

test('records only the current assets when no earlier deploy recorded any', () => {
	const site = tree({ 'demo/_app/immutable/entry/start.abc.js': 's' });
	const out = path.join(tree({}), 'history');

	keepRecentAssets({ site, previous: path.join(tree({}), 'missing'), out, dirs: ['_astro', 'demo/_app/immutable'], now: NOW });

	assert.deepEqual(manifest(out), { 'demo/_app/immutable/entry/start.abc.js': NOW.toISOString() });
});
