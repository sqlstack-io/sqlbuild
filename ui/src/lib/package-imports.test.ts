import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { preProcessFile } from 'typescript';
import { expect, it } from 'vitest';

const packages = resolve(import.meta.dirname, '../../node_modules/@sqlstack');

/** The imports under `src` that are neither its own files nor one of `allowed`'s packages. */
function foreignImports(src: string, allowed: Set<string>): string[] {
	const violations: string[] = [];
	for (const file of readdirSync(src, { recursive: true, encoding: 'utf8' })) {
		if (!/\.(svelte|[cm]?[jt]s|css)$/.test(file)) continue;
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
	return violations;
}

function declared(name: string): Set<string> {
	const manifest = JSON.parse(readFileSync(join(packages, name, 'package.json'), 'utf8'));
	return new Set([manifest.name, ...Object.keys(manifest.dependencies), ...Object.keys(manifest.peerDependencies)]);
}

for (const name of ['dagnet-ui', 'ui-kit']) {
	it(`${name} imports only its own files and declared dependencies`, () => {
		const allowed = declared(name);
		if (name === 'ui-kit') expect(allowed.has('@sqlstack/dagnet-ui')).toBe(false);
		expect(allowed.has('sqlbuild-ui')).toBe(false);
		expect(foreignImports(join(packages, name, 'src'), allowed)).toEqual([]);
	});
}

// `src/lib/shared` holds views on their way into dagnet-ui: a view there takes what it needs of this app as
// props and snippets, so moving it is moving its files.
it('a shared view imports only what dagnet-ui may import', () => {
	expect(foreignImports(resolve(import.meta.dirname, 'shared'), declared('dagnet-ui'))).toEqual([]);
});
