import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';

/** The seeded editor (`database/seeders`); the server rebuilds its own database before the scenarios. */
async function signIn(page: Page) {
    await page.goto('/admin/login');
    await page.getByLabel('Email').fill('editor@example.com');
    await page.getByLabel('Password').fill('password');
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page).toHaveURL(/\/admin$/);
}

async function newPost(page: Page, title: string) {
    await page.goto('/admin/posts/create');
    await page.getByPlaceholder('Post title').fill(title);
    await page.getByRole('textbox', { name: 'Paragraph' }).click();
}

/** The texts of the document's blocks, in order. */
async function blockTexts(page: Page) {
    return page
        .locator('[data-block] :is([data-rich-text], textarea)')
        .evaluateAll((fields) =>
            fields.map((field) => (field instanceof HTMLTextAreaElement ? field.value : (field.textContent ?? ''))),
        );
}

test.beforeEach(async ({ page }) => {
    await signIn(page);
});

test('writes a post in blocks without Markdown and publishes it', async ({ page }) => {
    const title = `Trip notes ${Date.now()}`;
    await newPost(page, title);

    await page.keyboard.type('## Before you go');
    await page.keyboard.press('Enter');
    await page.keyboard.type('Pack light and early');
    for (let step = 0; step < 5; step++) await page.keyboard.press('Shift+ArrowLeft');
    await page.keyboard.press('ControlOrMeta+b');
    await page.keyboard.press('End');
    await page.keyboard.press('Enter');
    await page.keyboard.type('- Passport');
    await page.keyboard.press('Enter');
    await page.keyboard.type('Tickets');
    await page.keyboard.press('Enter');
    await page.keyboard.press('Enter');
    await page.keyboard.type('/quo');
    await expect(page.getByRole('option', { name: 'Quote' })).toBeVisible();
    await page.keyboard.press('Enter');
    await page.keyboard.type('The journey matters.');

    await page.keyboard.press('ControlOrMeta+s');
    await expect(page.getByText('Draft saved.')).toBeVisible();
    await page.getByRole('button', { name: 'Publish now' }).click();
    await expect(page.getByText('Post published.')).toBeVisible();

    const slug = title.toLowerCase().replace(/\s+/g, '-');
    await page.goto(`/blog/${slug}`);
    const body = page.locator('.content');
    await expect(body.locator('h2')).toHaveText('Before you go');
    await expect(body.locator('p strong')).toHaveText('early');
    await expect(body.locator('ul li')).toHaveText(['Passport', 'Tickets']);
    await expect(body.locator('blockquote')).toContainText('The journey matters.');
});

test('moves blocks, undoes and redoes', async ({ page }) => {
    await newPost(page, `Order ${Date.now()}`);

    await page.keyboard.type('First');
    await page.keyboard.press('Enter');
    await page.keyboard.type('Second');
    await page.keyboard.press('ControlOrMeta+Shift+ArrowUp');
    expect(await blockTexts(page)).toEqual(['Second', 'First']);
    await expect(page.getByText('Paragraph block moved up.')).toBeAttached();

    // The caret stayed in the moved block.
    await page.keyboard.type('!');
    expect(await blockTexts(page)).toEqual(['Second!', 'First']);

    await page.keyboard.press('ControlOrMeta+z');
    await page.keyboard.press('ControlOrMeta+z');
    expect(await blockTexts(page)).toEqual(['First', 'Second']);

    await page.keyboard.press('ControlOrMeta+Shift+z');
    expect(await blockTexts(page)).toEqual(['Second', 'First']);
});

test('turns pasted HTML into blocks and inserts blocks from the menu', async ({ page }) => {
    await newPost(page, `Pasted ${Date.now()}`);

    // A paste event with what Google Docs puts on the clipboard; a real clipboard needs permissions headless lacks.
    await page.getByRole('textbox', { name: 'Paragraph' }).evaluate((field) => {
        const data = new DataTransfer();
        data.setData(
            'text/html',
            '<b style="font-weight:normal"><h2>From Docs</h2><ul><li><p>one</p></li><li><p>two</p></li></ul>' +
                '<p><span style="font-weight:700">Bold</span> words<script>alert(1)</script></p></b>',
        );
        data.setData('text/plain', 'From Docs');
        field.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }));
    });

    await expect(page.getByRole('textbox', { name: 'Heading 2' })).toHaveText('From Docs');
    await expect(page.getByRole('textbox', { name: 'List item, level 1' })).toHaveText(['one', 'two']);
    await expect(page.locator('[data-rich-text] strong')).toHaveText('Bold');
    await expect(page.locator('[data-rich-text] script')).toHaveCount(0);

    await page.getByRole('button', { name: 'Add block' }).click();
    await page.getByRole('combobox', { name: 'Search blocks' }).fill('separator');
    await page.keyboard.press('Enter');
    await expect(page.getByRole('group', { name: 'Separator', exact: true })).toBeFocused();
});
