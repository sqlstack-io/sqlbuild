import { expect, test } from '@playwright/test';

test('sign-in clears rejected passwords and returns to the requested page on success', async ({ page }) => {
	await page.route('**/api/auth/login-mode', (route) => route.fulfill({ json: { login_mode: 'password' } }));
	await page.route('**/api/auth/password/login', (route) => {
		const { username, password } = route.request().postDataJSON();
		return route.fulfill({ status: username === 'reader' && password === 'second' ? 204 : 401 });
	});
	await page.goto('/login?next=%2Fstatus%3Fmock%3D1');
	await expect(page).toHaveTitle('Sign in · SQLBuild');
	await page.getByLabel('Name').fill('reader');
	const password = page.getByLabel('Password');
	const submit = page.getByRole('button', { name: 'Sign in' });
	await password.fill('first');
	await submit.click();
	await expect(page.getByRole('alert')).toHaveText('That name and password did not match.');
	await expect(password).toHaveValue('');
	await password.fill('second');
	await submit.click();
	await expect(page).toHaveURL('/status?mock=1');
});

test('a service-only server offers no password form', async ({ page }) => {
	await page.route('**/api/auth/login-mode', (route) => route.fulfill({ json: { login_mode: 'keys' } }));
	await page.goto('/login');
	await expect(page.getByTestId('keys-only')).toBeVisible();
	await expect(page.getByLabel('Password')).toHaveCount(0);
});
