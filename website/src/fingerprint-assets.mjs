// Adds a content hash to the URL of every stylesheet and script the built pages load from public/,
// such as styles.css?v=3f2a9c1e. Those files keep their names between deploys, so without it a
// browser can pair a new page with the stylesheet or script it cached before the deploy, and the
// page looks broken until a hard refresh. Astro's own bundles in _astro/ are already hashed by name.
import { createHash } from 'node:crypto';
import { existsSync } from 'node:fs';
import { readdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

// href="styles.css" and src="/site.js" in pages; './spans.js' in imports and new URL() in scripts.
const PAGE_REF = /(\s(?:href|src)=["'])([^"'?#:]+\.(?:css|m?js))(?=["'])/g;
const SCRIPT_REF = /(["'])(\.{1,2}\/[^"'?#$]+\.m?js)(?=\1)/g;

export default function fingerprintAssets() {
	return {
		name: 'fingerprint-assets',
		hooks: {
			'astro:build:done': async ({ dir }) => {
				const root = fileURLToPath(dir);
				const hashes = new Map();

				const resolve = (from, url) => (url.startsWith('/') ? path.join(root, url) : path.join(path.dirname(from), url));

				// Rewrites the references in one file, then returns that file's hash, so a script's hash
				// also changes when a script it imports changes.
				const stamp = async (file, pattern) => {
					const text = await readFile(file, 'utf8');
					let out = '';
					let last = 0;
					for (const match of text.matchAll(pattern)) {
						const [whole, before, url] = match;
						const target = resolve(file, url);
						if (target.includes(`${path.sep}_astro${path.sep}`) || !existsSync(target)) continue;
						out += text.slice(last, match.index) + before + url + '?v=' + (await hashOf(target));
						last = match.index + whole.length;
					}
					out += text.slice(last);
					if (out !== text) await writeFile(file, out);
					return out;
				};

				const hashOf = async (file) => {
					if (!hashes.has(file)) {
						hashes.set(file, (async () => {
							const text = /\.m?js$/.test(file) ? await stamp(file, SCRIPT_REF) : await readFile(file);
							return createHash('sha256').update(text).digest('hex').slice(0, 8);
						})());
					}
					return hashes.get(file);
				};

				for (const entry of await readdir(root, { recursive: true })) {
					if (entry.endsWith('.html')) await stamp(path.join(root, entry), PAGE_REF);
				}
			},
		},
	};
}
