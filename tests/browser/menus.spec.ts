import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';

/** The seeded admin (`database/seeders`); menus are theirs alone. */
async function signIn(page: Page) {
    await page.goto('/admin/login');
    await page.getByLabel('Email').fill('admin@example.com');
    await page.getByLabel('Password').fill('password');
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page).toHaveURL(/\/admin$/);
}

/** The items of the menu being edited, with two spaces per level, as the editor shows them. */
async function structure(page: Page) {
    return page
        .getByRole('list', { name: 'Menu items' })
        .locator(':scope > li')
        .evaluateAll((rows) =>
            rows.map((row) => {
                const depth = Math.round(parseFloat((row as HTMLElement).style.marginLeft || '0') / 2);
                const name = row.querySelector('p span')?.textContent ?? '';

                return '  '.repeat(depth) + name;
            }),
        );
}

test('builds a menu with the keyboard and the mouse, and the theme shows it', async ({ page }) => {
    await signIn(page);

    await page.goto('/admin/menus');
    await page.getByLabel('Name').fill(`Header ${Date.now()}`);
    await page.getByRole('button', { name: 'Add menu' }).click();
    await expect(page.getByText('Menu created. Add its items.')).toBeVisible();

    await page.getByRole('checkbox', { name: 'About', exact: true }).check();
    await page.getByRole('checkbox', { name: /Team/ }).check();
    await page.getByRole('button', { name: 'Add to menu' }).first().click();
    await expect.poll(() => structure(page)).toEqual(['About', 'Team']);

    const nest = page.getByRole('button', { name: 'Nest under the item above: Team' });
    await nest.focus();
    await page.keyboard.press('Enter');
    await expect.poll(() => structure(page)).toEqual(['About', '  Team']);
    await expect(page.getByText('Team nested under the item above.')).toBeAttached();
    await expect(page.getByRole('button', { name: 'Nest under the item above: Team' })).toBeFocused();

    await page.getByText('Custom link').click();
    await page.getByLabel('Address').fill('/blog');
    await page.getByLabel('Label', { exact: true }).fill('Blog');
    await page.getByRole('button', { name: 'Add to menu' }).last().click();
    await expect.poll(() => structure(page)).toEqual(['About', '  Team', 'Blog']);

    const rows = page.getByRole('list', { name: 'Menu items' }).locator(':scope > li');
    await rows.nth(2).dragTo(rows.nth(0), { targetPosition: { x: 40, y: 3 } });
    await expect.poll(() => structure(page)).toEqual(['Blog', 'About', '  Team']);

    await page.getByLabel('Shown in').selectOption({ label: 'Primary menu' });
    await page.getByRole('button', { name: 'Save menu' }).click();
    await expect(page.getByText('Menu saved.')).toBeVisible();
    await expect.poll(() => structure(page)).toEqual(['Blog', 'About', '  Team']);

    await page.goto('/about');
    const nav = page.getByRole('navigation', { name: 'Main' });
    await expect(nav.locator('a')).toHaveText(['Blog', 'About', 'Team']);
    await expect(nav.getByRole('link', { name: 'About' })).toHaveAttribute('aria-current', 'page');
    // The sublist is a dropdown that opens on hover or focus...
    const submenu = nav.locator('li:has(> a[aria-current="page"]) > ul');
    await expect(submenu.locator('a', { hasText: 'Team' })).toBeHidden();
    await nav.getByRole('link', { name: 'About' }).focus();
    await expect(submenu.getByRole('link', { name: 'Team' })).toBeVisible();

    await page.setViewportSize({ width: 420, height: 800 });
    const toggle = nav.getByRole('button', { name: 'Menu' });
    await expect(toggle).toHaveAttribute('aria-expanded', 'false');
    await expect(nav.getByRole('link', { name: 'Blog' })).toBeHidden();
    await toggle.click();
    await expect(toggle).toHaveAttribute('aria-expanded', 'true');
    await expect(nav.getByRole('link', { name: 'Blog' })).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(toggle).toHaveAttribute('aria-expanded', 'false');
    await expect(toggle).toBeFocused();
});
