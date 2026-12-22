import { expect, test } from './fixtures';
import type { Page } from '@playwright/test';

/** The example plugins (`examples/plugins/`), which the server builds and installs (`scripts/browser-tests-server.mjs`). */
const examples = ['Reading time', 'Table of contents', 'Content stats'];

async function signIn(page: Page) {
    await page.goto('/admin/login');
    await page.getByLabel('Email').fill('admin@example.com');
    await page.getByLabel('Password').fill('password');
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page).toHaveURL(/\/admin$/);
}

test('the example plugins work together, from the editor to the site and the admin', async ({ page }) => {
    await signIn(page);
    for (const name of examples) {
        await page.goto('/admin/plugins');
        await page.getByRole('button', { name: `Turn on ${name}` }).click();
        await page
            .getByRole('dialog', { name: `Turn on ${name}?` })
            .getByRole('button', { name: 'Turn on' })
            .click();
        await expect(page.getByText(`${name} is on.`)).toBeVisible();
    }

    // A post with headings and the table of contents block...
    const title = `Forging ${Date.now()}`;
    await page.goto('/admin/posts/create');
    await page.getByPlaceholder('Post title').fill(title);
    await page.getByRole('textbox', { name: 'Paragraph' }).click();
    await page.keyboard.type('/contents');
    await expect(page.getByRole('option', { name: 'Table of contents' })).toBeVisible();
    await page.keyboard.press('Enter');
    const block = page.getByRole('group', { name: 'Table of contents block from Table of contents' });
    await expect(block.getByText('The headings of the post will be listed here.')).toBeVisible();
    await block.getByLabel('Title').fill('In this post');
    await page.getByRole('button', { name: 'Add block' }).last().click();
    await page.keyboard.type('Heading');
    await page.keyboard.press('Enter');
    await page.keyboard.type('Heat the iron');
    await page.keyboard.press('Enter');
    await page.keyboard.type('Until it glows.');

    await page.keyboard.press('ControlOrMeta+s');
    await expect(page.getByText('Draft saved.')).toBeVisible();
    await page.getByRole('button', { name: 'Publish now' }).click();
    await expect(page.getByText('Post published.')).toBeVisible();
    const editor = page.url();

    // ...shows on the site with links to them, and how long it takes to read...
    const address = `/blog/${title.toLowerCase().replace(/\s+/g, '-')}`;
    await page.goto(address);
    await expect(page.getByText('1 min read')).toBeVisible();
    const contents = page.getByRole('navigation', { name: 'In this post' });
    await contents.getByRole('link', { name: 'Heat the iron' }).click();
    await expect(page).toHaveURL(/#h-heat-the-iron$/);
    await expect(page.locator('#h-heat-the-iron')).toBeInViewport();

    // ...unless its author says not to, in the plugin's panel.
    await page.goto(editor);
    await page.getByLabel("Don't show the reading time").check();
    await page.keyboard.press('ControlOrMeta+s');
    await expect(page.getByText('Post saved.')).toBeVisible();
    await page.goto(address);
    await expect(page.getByRole('navigation', { name: 'In this post' })).toBeVisible();
    await expect(page.getByText('1 min read')).toHaveCount(0);
    await page.goto('/admin/posts');
    await expect(page.getByRole('row', { name: title }).getByText('Hidden')).toBeVisible();

    // A page of components: counting with a button, and a form...
    await page.goto('/admin');
    await expect(page.getByRole('heading', { name: 'Content stats' })).toBeVisible();
    await page.getByRole('link', { name: 'By month' }).click();
    await page.getByRole('button', { name: 'Count all posts' }).click();
    await expect(page.getByText(/^Counted all posts: \d+\.$/)).toBeVisible();
    await page.getByLabel('Posts a month').fill('1');
    await page.getByRole('button', { name: 'Save the goal' }).click();
    await expect(page.getByText('Goal saved.')).toBeVisible();
    await expect(page.getByText('Met', { exact: true }).first()).toBeVisible();

    // ...and one of the plugin's own HTML, in its frame.
    await page.getByRole('link', { name: 'See the chart' }).click();
    const chart = page.frameLocator('iframe[title="Chart"]');
    await expect(chart.getByRole('heading', { name: /^Posts by month, \d{4}$/ })).toBeVisible();
    await expect(chart.getByRole('list', { name: /^Posts by month/ }).getByRole('button')).toHaveCount(12);
    await expect(chart.getByText('Goal: 1')).toBeVisible();

    // Leave the plugins off, as the other scenarios expect them...
    for (const name of examples) {
        await page.goto('/admin/plugins');
        const card = page.getByRole('listitem').filter({ has: page.getByRole('heading', { name, level: 2 }) });
        await card.getByRole('button', { name: 'Turn off' }).click();
        await page.getByRole('dialog').getByRole('button', { name: 'Turn off' }).click();
        await expect(page.getByText(`${name} is off.`)).toBeVisible();
    }
});
