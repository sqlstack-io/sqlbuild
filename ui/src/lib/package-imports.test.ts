import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { preProcessFile } from 'typescript';
import { expect, it } from 'vitest';

const packages = resolve(import.meta.dirname, '../../node_modules/@sqlstack');

for (const name of ['dagnet-ui', 'ui-kit']) {
	it(`${name} imports only its own files and declared dependencies`, () => {
		const root = join(packages, name);
		const manifest = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'));
		const allowed = new Set([manifest.name, ...Object.keys(manifest.dependencies), ...Object.keys(manifest.peerDependencies)]);
		if (name === 'ui-kit') expect(allowed.has('@sqlstack/dagnet-ui')).toBe(false);
		expect(allowed.has('sqlbuild-ui')).toBe(false);
		const src = join(root, 'src');
		const violations: string[] = [];
		for (const file of readdirSync(src, { recursive: true, encoding: 'utf8' })) {
			if (!/\.(svelte|ts|css)$/.test(file)) continue;
			const path = join(src, file);
			const source = readFileSync(path, 'utf8');
			const imports = file.endsWith('.css')
				? [...source.matchAll(/@import\s+['"]([^'"]+)/g)].map((match) => match[1])
				: preProcessFile(source).importedFiles.map((ref) => ref.fileName);
			for (const specifier of imports) {
				if (file.endsWith('.test.ts') && specifier === 'vitest') continue;
				const dependency = specifier.split('/').slice(0, specifier.startsWith('@') ? 2 : 1).join('/');
				const local = specifier.startsWith('.') && !relative(src, resolve(dirname(path), specifier)).startsWith('..');
				if (!local && !allowed.has(dependency)) violations.push(`${file}: ${specifier}`);
			}
		}
		expect(violations).toEqual([]);
	});
}
