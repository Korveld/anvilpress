import AxeBuilder from '@axe-core/playwright';
import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';

/** Fails with the rules and elements axe flags on the page, in both colour schemes the theme follows. */
async function expectAccessible(page: Page) {
    for (const colorScheme of ['light', 'dark'] as const) {
        await page.emulateMedia({ colorScheme });
        const results = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
        const violations = results.violations.map((violation) => ({
            rule: violation.id,
            impact: violation.impact,
            targets: violation.nodes.map((node) => node.target.join(' ')),
        }));

        expect(violations, `${page.url()} in the ${colorScheme} scheme`).toEqual([]);
    }
}

test('a guest reads the site on the base theme', async ({ page }) => {
    await page.goto('/');
    await expect(page.getByRole('heading', { level: 1, name: 'Latest posts' })).toBeVisible();
    await expectAccessible(page);

    await page.getByRole('link', { name: 'Hello, AnvilPress' }).click();
    await expect(page).toHaveURL(/\/blog\/hello-anvilpress$/);
    await expect(page.getByRole('heading', { level: 1, name: 'Hello, AnvilPress' })).toBeVisible();
    await expect(page.getByRole('link', { name: '#rust' })).toBeVisible();
    await expectAccessible(page);

    await page.getByRole('main').getByRole('link', { name: 'News' }).click();
    await expect(page).toHaveURL(/\/category\/news$/);
    await expect(page.getByRole('heading', { level: 1, name: 'News' })).toBeVisible();
    await expect(page.getByRole('link', { name: 'Hello, AnvilPress' })).toBeVisible();
    await expectAccessible(page);

    const search = page.getByRole('search');
    await search.getByLabel('Search the site').fill('AnvilPress');
    await search.getByLabel('Search the site').press('Enter');
    await expect(page).toHaveURL(/\/search\?q=AnvilPress$/);
    await expect(page.getByRole('status')).toContainText('“AnvilPress”');
    await expect(page.getByRole('link', { name: 'Hello, AnvilPress' })).toBeVisible();
    await expectAccessible(page);

    const nav = page.getByRole('navigation', { name: 'Main' });
    await nav.getByRole('link', { name: 'About' }).hover();
    await nav.getByRole('link', { name: 'Team' }).click();
    await expect(page).toHaveURL(/\/about\/team$/);
    await expect(page.getByRole('heading', { level: 1, name: 'Team' })).toBeVisible();
    await expect(
        page.getByRole('navigation', { name: 'Breadcrumb' }).getByRole('link', { name: 'About' }),
    ).toBeVisible();
    await expect(nav.locator('a[aria-current="page"]')).toHaveText('Team');
    await expectAccessible(page);

    const missing = await page.goto('/no-such-page');
    expect(missing?.status()).toBe(404);
    await expect(page.getByRole('heading', { level: 1, name: 'Page not found' })).toBeVisible();
    await expectAccessible(page);

    await page.getByRole('link', { name: 'Go to the home page' }).click();
    await expect(page).toHaveURL(/\/$/);
});

test('the skip link takes keyboard users to the content', async ({ page }) => {
    await page.goto('/');
    await page.keyboard.press('Tab');

    const skip = page.getByRole('link', { name: 'Skip to content' });
    await expect(skip).toBeFocused();
    await expect(skip).toBeInViewport();
    await page.keyboard.press('Enter');
    await expect(page).toHaveURL(/#content$/);
    await expect(page.locator('#content')).toBeFocused();
});
