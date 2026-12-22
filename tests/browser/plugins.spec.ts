import { expect, test } from './fixtures';
import type { Page } from '@playwright/test';

/** The seeded admin (`database/seeders`); the server loads the fixture plugins (`PLUGINS_PATHS`). */
async function signIn(page: Page) {
    await page.goto('/admin/login');
    await page.getByLabel('Email').fill('admin@example.com');
    await page.getByLabel('Password').fill('password');
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page).toHaveURL(/\/admin$/);
}

test('an admin turns a plugin on, and its block goes into a post from the block menu', async ({ page }) => {
    await signIn(page);

    // Turning on asks to confirm what the plugin may reach...
    await page.goto('/admin/plugins');
    await page.getByRole('button', { name: 'Turn on Greeter' }).click();
    const dialog = page.getByRole('dialog', { name: 'Turn on Greeter?' });
    await expect(dialog.getByText('Send requests to api.example.com')).toBeVisible();
    await dialog.getByRole('button', { name: 'Turn on' }).click();
    await expect(page.getByText('Greeter is on.')).toBeVisible();

    // The plugin's block is in the menu, with a form for its fields and the server's rendering of it...
    const title = `Greeted ${Date.now()}`;
    await page.goto('/admin/posts/create');
    await page.getByPlaceholder('Post title').fill(title);
    await page.getByRole('textbox', { name: 'Paragraph' }).click();
    await page.keyboard.type('/greet');
    await expect(page.getByRole('option', { name: 'Greeting' })).toBeVisible();
    await page.keyboard.press('Enter');
    const block = page.getByRole('group', { name: 'Greeting block from Greeter' });
    await expect(block.getByLabel('Mood')).toHaveValue('cheerful');
    await block.getByLabel('Mood').selectOption('calm');
    await expect(block.locator('.greeter')).toHaveText('Greetings from a plugin');

    await page.keyboard.press('ControlOrMeta+s');
    await expect(page.getByText('Draft saved.')).toBeVisible();
    await page.getByRole('button', { name: 'Publish now' }).click();
    await expect(page.getByText('Post published.')).toBeVisible();

    await page.goto(`/blog/${title.toLowerCase().replace(/\s+/g, '-')}`);
    await expect(page.locator('.content .greeter')).toHaveText('Greetings from a plugin');

    // Its page in the admin, under its name in the menu: a form the server checks, and an action to confirm first...
    await page.goto('/admin');
    await page.getByRole('group', { name: 'Greeter' }).getByRole('link', { name: 'Greetings' }).click();
    await expect(page.getByText('Greetings are going out.')).toBeVisible();
    await page.getByLabel('Name').fill('Ada');
    await page.getByRole('button', { name: 'Send' }).click();
    await expect(page.getByText('The greeter did it.')).toBeVisible();
    await page.getByRole('button', { name: 'Stop greeting' }).click();
    const confirmation = page.getByRole('dialog');
    await expect(confirmation.getByText('Readers will miss it.')).toBeVisible();
    await confirmation.getByRole('button', { name: 'Stop greeting' }).click();
    await expect(page.getByText('The greeter did it.')).toBeVisible();
    await expect(confirmation).toBeHidden();

    // Off again, the block stays in the post and shows nothing...
    await page.goto('/admin/plugins');
    await page.getByRole('button', { name: 'Turn off' }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Turn off' }).click();
    await expect(page.getByText('Greeter is off.')).toBeVisible();
    await page.goto(`/blog/${title.toLowerCase().replace(/\s+/g, '-')}`);
    await expect(page.locator('.content .greeter')).toHaveCount(0);
});
