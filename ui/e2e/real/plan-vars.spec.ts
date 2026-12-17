import { expect, test } from '@playwright/test';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { RealServer } from './server';

// After `--vars`, the Plan page lists the project's variables as the location published them: one the project
// declares and a model reads, and one only a job's settings set, each with its value and where it comes from.
test.describe.configure({ mode: 'serial' });
test.use({ viewport: { width: 1440, height: 900 } });

let server: RealServer;

test.beforeAll(async () => {
	test.setTimeout(300_000);
	server = new RealServer({ projectToml: '[vars]\nregion = "eu"\n' });
	writeFileSync(
		join(server.dir, 'sql/models/staging/region_note.sql'),
		'MODEL (\n  description "The region this build is for",\n  columns (\n    region (type VARCHAR),\n  ),\n);\n\nSELECT \'@@region\' AS region\n'
	);
	// The nightly group's jobs must set the same vars, so each of them sets this one.
	for (const name of ['load_job', 'stage_job', 'hold_job']) {
		const job = join(server.dir, `orchestration/jobs/${name}.toml`);
		writeFileSync(job, `${readFileSync(job, 'utf8')}\n[settings]\nvars = { batch_size = 500 }\n`);
	}
	await server.up();
});

test.afterAll(async () => {
	await server?.down();
});

test('a build that runs a job lists the declared variable and the one only the job sets', async ({ page }) => {
	test.setTimeout(180_000);
	await page.goto(`${server.uiUrl}/plan`);
	const box = page.getByRole('textbox', { name: 'Command' });
	await box.fill('sqb build --select job:stage_job --vars ');
	await box.press('End');
	const list = page.getByTestId('assist-detail');
	const row = (name: string) => list.getByRole('option').filter({ has: page.locator('code.name', { hasText: new RegExp(`^${name}$`) }) });
	await expect(row('region')).toBeVisible({ timeout: 60_000 });
	await expect(row('region')).toContainText('eu');
	await expect(row('batch_size')).toContainText('500');
	await row('region').hover();
	await expect(list).toContainText('1 SQL node');
	await row('batch_size').hover();
	await expect(list).toContainText('Not declared');
	await expect(list).toContainText('stage_job [settings] vars');
});
