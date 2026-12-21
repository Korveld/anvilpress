import type { Page } from '@playwright/test';

import { expect, test } from './fixtures';

/** The seeded admin (`database/seeders`), who sees every page of the admin. */
async function signIn(page: Page) {
    await page.goto('/admin/login');
    await page.getByLabel('Email').fill('admin@example.com');
    await page.getByLabel('Password').fill('password');
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page).toHaveURL(/\/admin$/);
}

// The fixture fails a scenario on any violation; these walk every page and the Alpine components on them.

test('the admin runs under its Content Security Policy', async ({ page }) => {
    await page.goto('/admin/login');
    await expect(page.locator('html')).not.toHaveAttribute('data-theme');
    await signIn(page);

    // The theme switcher, and the inline script that applies the choice before the next page paints...
    await page.getByRole('button', { name: 'Dark theme' }).click();
    await expect(page.getByRole('button', { name: 'Dark theme' })).toHaveAttribute('aria-pressed', 'true');
    await page.reload();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    await page.getByRole('button', { name: 'System theme' }).click();

    for (const path of [
        '/admin/posts',
        '/admin/pages',
        '/admin/categories',
        '/admin/tags',
        '/admin/media',
        '/admin/themes',
        '/admin/menus',
        '/admin/users',
        '/admin/activity',
        '/admin/settings',
        '/admin/profile',
        '/admin/profile/two-factor',
        '/admin/styleguide',
    ]) {
        const response = await page.goto(path);
        expect(response?.status(), path).toBe(200);
        // Fonts and lazy styles load after the page itself...
        await page.waitForLoadState('networkidle');
    }

    // The confirm dialog on the styleguide...
    await page.goto('/admin/styleguide');
    // The first Delete is the plain button among the buttons; the second opens a confirm dialog...
    await page.getByRole('button', { name: 'Delete', exact: true }).nth(1).click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await page.getByRole('button', { name: 'Cancel' }).click();
    await expect(page.getByRole('dialog')).toBeHidden();

    // The reading settings show the page picker only for a static home page...
    await page.goto('/admin/settings/reading');
    const picker = page.getByLabel('Home page', { exact: true });
    await page.getByLabel('A page; the posts move to').check();
    await expect(picker).toBeVisible();
    await page.getByLabel('Your latest posts').check();
    await expect(picker).toBeHidden();

    // Focusing a custom format picks it...
    await page.goto('/admin/settings');
    await page.getByLabel('Custom date format').focus();
    await expect(page.locator('input[name="date_format"][value="custom"]')).toBeChecked();
});

test('the editor runs under the admin policy', async ({ page }) => {
    await signIn(page);
    await page.goto('/admin/posts/create');
    await page.getByPlaceholder('Post title').fill('Under the policy');
    await page.getByRole('textbox', { name: 'Paragraph' }).click();
    await page.keyboard.type('Nothing here needs eval.');
    await page.waitForLoadState('networkidle');
});

test('the public site runs under its Content Security Policy', async ({ page }) => {
    for (const path of ['/', '/blog/hello-anvilpress', '/category/news', '/search?q=AnvilPress', '/about/team']) {
        const response = await page.goto(path);
        expect(response?.status(), path).toBe(200);
        await page.waitForLoadState('networkidle');
    }

    const missing = await page.goto('/no-such-page');
    expect(missing?.status()).toBe(404);
    await page.waitForLoadState('networkidle');
});
