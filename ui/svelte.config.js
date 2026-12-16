import adapter from '@sveltejs/adapter-static';

/** @type {import('@sveltejs/kit').Config} */
const config = {
	compilerOptions: {
		// Force runes mode for the project, except for libraries. Can be removed in svelte 6.
		runes: ({ filename }) => (filename.split(/[/\\]/).includes('node_modules') ? undefined : true)
	},
	kit: {
		// Wire types come from the client generated from the server's OpenAPI document. The logos
		// and favicon are the website's approved files, so the two cannot drift apart.
		alias: { $control: '../clients/typescript/src', $website: '../website' },
		// `npm run check` type-checks the Playwright specs and their support code too.
		typescript: { config: (tsconfig) => ({ ...tsconfig, include: [...tsconfig.include, '../e2e/**/*.ts', '../playwright.config.ts'] }) },
		// `sqb server` serves the UI at the root; a build for another path, such as the static
		// demo at `/demo`, sets SQB_UI_BASE and links through `$lib/paths`.
		paths: { base: process.env.SQB_UI_BASE ?? '' },
		// A tab opened before a new build asks for files that build replaced, and shows the page
		// unstyled until it reloads. Checking for a new build each minute makes the next click a
		// full page load instead.
		version: { pollInterval: 60_000 },
		// SPA mode: static build with client-side routing. There is no Node
		// server in production; the SQLBuild server serves the built assets.
		// The served page carries this policy as a meta tag with the hash of SvelteKit's start
		// script; sqb server adds frame-ancestors, which a meta tag cannot set.
		csp: {
			mode: 'hash',
			directives: {
				'default-src': ['self'],
				// WebAssembly for sqb's selector parser ($lib/selection/selector-syntax.ts); still no eval of JavaScript.
				'script-src': ['self', 'wasm-unsafe-eval'],
				'style-src': ['self', 'unsafe-inline'],
				'img-src': ['self', 'data:'],
				'connect-src': ['self'],
				'object-src': ['none'],
				'base-uri': ['none'],
				'form-action': ['self']
			}
		},
		adapter: adapter({
			fallback: 'index.html',
			pages: 'build',
			assets: 'build',
			precompress: false
		})
	}
};

export default config;
