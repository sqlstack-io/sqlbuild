// Opens a catalog model's Preview on its SQL tab and closes it once the rows, or why there are none, show.
// The recorder does it so the recording holds each model's preview, and the demo check does it so a preview
// the replay can't answer shows up as a broken page.

/** Whatever a finished preview shows: its rows, or the note in their place. */
export const PREVIEW_SHOWN = '[data-testid="preview-rows"] table, [data-testid="preview-note"]';

/**
 * @param {import('@playwright/test').Page} page A catalog page on its SQL tab.
 * @returns {Promise<string | null>} The note shown in place of rows, or null when rows show or the page has no Preview.
 */
export async function openPreview(page) {
	const button = page.locator('[data-testid="catalog-preview-rows"]');
	if (!(await button.count())) return null;
	await button.click();
	// A preview reads the warehouse, which can take a while on a cold warehouse.
	await page.locator(PREVIEW_SHOWN).first().waitFor({ timeout: 120_000 });
	const note = page.locator('[data-testid="preview-note"]');
	const said = (await note.count()) ? (await note.innerText()).trim() : null;
	await page.keyboard.press('Escape');
	await page.locator('[data-testid="preview-modal"]').waitFor({ state: 'detached' });
	return said;
}
