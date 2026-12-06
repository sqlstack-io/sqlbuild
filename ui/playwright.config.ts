import { defineConfig } from '@playwright/test';

// The UI's browser suite against the mock client with awkward data, and a few flows against a real
// server (the `real` project); it is not part of `npm test`.
// CI builds the UI with source maps (`npm run build -- --sourcemap`), which the work budgets read,
// and runs the layout and work-budget projects as required steps, and the perf project in its own job,
// which reports its timings but does not block merges.
export default defineConfig({
	testDir: './e2e',
	timeout: 120_000,
	fullyParallel: true,
	// Timing guards run once the rest has finished, so they have the machine to themselves.
	projects: [
		{ name: 'layout', testIgnore: [/(perf|budgets)\.spec\.ts/, /\/real\//] },
		{ name: 'budgets', testMatch: /budgets\.spec\.ts/ },
		{ name: 'perf', testMatch: /perf\.spec\.ts/, dependencies: ['layout'] },
		// A real `sqb server` and location (`SQB`, default the one on PATH) behind the built UI; CI runs it
		// with the wheel it builds from the same commit.
		{ name: 'real', testMatch: /\/real\/.*\.spec\.ts/, testIgnore: [/\.faults\.spec\.ts/, /\/run-timeline-rows\.spec\.ts/] },
		// The real server's timeline frame guards, apart from `real`: CI runs them on a runner of their own, so no
		// other server builds on the machine while they measure.
		{ name: 'real-timing', testMatch: /\/real\/run-timeline-rows\.spec\.ts/ },
		// Real outages on the same harness: minutes of waiting each, so CI runs them beside `real`, nightly and when
		// the code they cover changes.
		{ name: 'faults', testMatch: /\/real\/.*\.faults\.spec\.ts/ }
	],
	use: {
		baseURL: process.env.UI_URL || 'http://127.0.0.1:4175',
		launchOptions: process.env.CHROME_PATH ? { executablePath: process.env.CHROME_PATH } : {}
	},
	webServer: process.env.UI_URL
		? undefined
		: {
				command: 'npx vite preview --host 127.0.0.1 --port 4175 --strictPort',
				url: 'http://127.0.0.1:4175',
				reuseExistingServer: false
			}
});
