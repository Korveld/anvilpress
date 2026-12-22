import { expect, test } from './fixtures';

test('a token made in the profile writes through the API until it is revoked', async ({ page, request }) => {
    await page.goto('/admin/login');
    await page.getByLabel('Email').fill('editor@example.com');
    await page.getByLabel('Password').fill('password');
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page).toHaveURL(/\/admin$/);

    await page.goto('/admin/profile');
    await page.getByRole('link', { name: 'Manage API tokens' }).click();
    const name = `Phone ${Date.now()}`;
    await page.getByLabel('Name').fill(name);
    await page.getByLabel('Access').selectOption('Read and write');
    await page.getByLabel('Your password').fill('password');
    await page.getByRole('button', { name: 'Create token' }).click();
    await expect(page.getByRole('heading', { name: 'Your new token' })).toBeVisible();
    const token = (await page.getByText(/^anvil_\w{40}$/).textContent()) ?? '';

    // `request` has no cookies of the page: only the token signs it in...
    const headers = { Authorization: `Bearer ${token}`, Accept: 'application/json' };
    const title = `Sent ${Date.now()}`;
    const created = await request.post('/api/v1/posts', { headers, data: { title, status: 'published' } });
    expect(created.status()).toBe(201);
    await page.goto(((await created.json()) as { url: string }).url);
    await expect(page.getByRole('heading', { name: title })).toBeVisible();

    // The token is never shown again, and revoking it ends it at once...
    await page.goto('/admin/profile/api-tokens');
    await expect(page.getByText(token)).toHaveCount(0);
    await page.getByRole('row', { name }).getByRole('button', { name: 'Revoke' }).click();
    await page.getByRole('dialog', { includeHidden: false }).getByRole('button', { name: 'Revoke' }).click();
    await expect(page.getByText('Token revoked.')).toBeVisible();
    expect((await request.get('/api/v1/me', { headers })).status()).toBe(401);
});
