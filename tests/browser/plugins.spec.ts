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

test("a plugin's own page runs in a frame that reaches the admin only over the bridge", async ({
    page,
    cspViolations,
}) => {
    await signIn(page);
    await page.goto('/admin/plugins');
    await page.getByRole('button', { name: 'Turn on Greeter' }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Turn on' }).click();
    await expect(page.getByText('Greeter is on.')).toBeVisible();

    await page.getByRole('group', { name: 'Greeter' }).getByRole('link', { name: 'Greeting desk' }).click();
    const desk = page.frameLocator('iframe[title="Greeting desk"]');
    const toasts = page.getByRole('status');

    // A call's data, a refused field, and what an action says...
    await expect(desk.locator('#count')).toHaveText('3, 5, 8');
    await expect(toasts.getByText('The greeter did it.')).toBeVisible();
    await toasts.getByRole('button', { name: 'Dismiss' }).click();
    await expect(toasts.getByText('The greeter did it.')).toHaveCount(0);
    await desk.getByRole('button', { name: 'Greet' }).click();
    await expect(desk.getByRole('alert')).toHaveText('Name is required.');
    await desk.getByLabel('Name').fill('Ada');
    await desk.getByRole('button', { name: 'Greet' }).click();
    await expect(toasts.getByText('The greeter did it.')).toBeVisible();
    await desk.getByRole('button', { name: 'Wave' }).click();
    await expect(toasts.getByText('Hello, <b>admin</b>.')).toBeVisible();

    // The frame grows with the page, and follows the theme...
    const iframe = page.locator('iframe[title="Greeting desk"]');
    await desk.getByRole('button', { name: 'Show more' }).click();
    await expect.poll(async () => (await iframe.boundingBox())?.height).toBeGreaterThan(900);
    await page.getByRole('button', { name: 'Dark theme' }).click();
    await expect(desk.locator('body')).toHaveCSS('background-color', 'rgb(9, 9, 11)');
    await page.getByRole('button', { name: 'Light theme' }).click();
    await expect(desk.locator('body')).toHaveCSS('background-color', 'rgb(250, 250, 250)');
    await page.getByRole('button', { name: 'System theme' }).click();

    // Nothing of the admin is within reach of the plugin's scripts...
    const frame = page.frames().find((candidate) => candidate.url().includes('/plugin-ui/greeter/'));
    if (!frame) throw new Error('the frame is not there');
    const attempts = await frame.evaluate(async () => {
        const attempt = async (what: () => unknown) => {
            try {
                await what();
                return 'reached';
            } catch (error) {
                return (error as Error).name;
            }
        };

        return {
            origin: window.origin,
            cookie: await attempt(() => document.cookie),
            storage: await attempt(() => localStorage.length),
            document: await attempt(() => window.parent.document.body),
            network: await attempt(() => fetch('/admin/posts')),
        };
    });
    expect(attempts).toEqual({
        origin: 'null',
        cookie: 'SecurityError',
        storage: 'SecurityError',
        document: 'SecurityError',
        network: 'TypeError',
    });
    // The refused request is the violation this scenario means to cause...
    await expect.poll(() => cspViolations.length).toBeGreaterThan(0);
    expect(cspViolations.filter((violation) => !violation.includes('/admin/posts'))).toEqual([]);
    cspViolations.length = 0;

    // A message from another window isn't the plugin's...
    await page.evaluate(() => {
        window.postMessage({ anvilpress: 1, type: 'notify', message: 'Forged' }, '*');
        window.postMessage({ anvilpress: 1, type: 'navigate', link: { admin: '/admin/users' } }, '*');
    });
    // ...and the plugin's own can't lead out of the admin, only around it.
    await desk.getByRole('button', { name: 'Leave the admin' }).click();
    await desk.getByRole('button', { name: 'Wave' }).click();
    await expect(toasts.getByText('Hello, <b>admin</b>.').last()).toBeVisible();
    await expect(page.getByText('Forged')).toHaveCount(0);
    await expect(page).toHaveURL(/\/admin\/p\/greeter\/desk$/);
    await desk.getByRole('button', { name: 'See drafts' }).click();
    await expect(page).toHaveURL(/\/admin\/posts\?status=draft$/);

    // Nor can the frame take what it knows to another site by going there...
    await page.goBack();
    await expect(desk.locator('#count')).toHaveText('3, 5, 8');
    await page
        .frames()
        .find((candidate) => candidate.url().includes('/plugin-ui/greeter/'))
        ?.evaluate(() => void setTimeout(() => location.assign('https://evil.example/?notes'), 0));
    await expect.poll(() => cspViolations.some((violation) => violation.includes('evil.example'))).toBe(true);
    cspViolations.length = 0;

    // Opened by itself, the document is as cut off as in its frame...
    await page.goto('/plugin-ui/greeter/desk.html');
    expect(await page.evaluate(() => window.origin)).toBe('null');

    await page.goto('/admin/plugins');
    await page.getByRole('button', { name: 'Turn off' }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Turn off' }).click();
    await expect(page.getByText('Greeter is off.')).toBeVisible();
});

test("a plugin's panel is saved with the post, and its card and column are in the admin", async ({ page }) => {
    await signIn(page);
    await page.goto('/admin/plugins');
    await page.getByRole('button', { name: 'Turn on Greeter' }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Turn on' }).click();
    await expect(page.getByText('Greeter is on.')).toBeVisible();

    // A new post's panel starts from the defaults; a wrong value is refused beside its field...
    await page.goto('/admin/posts/create');
    await page.getByPlaceholder('Post title').fill(`Saluted ${Date.now()}`);
    const salutation = page.getByLabel('Salutation');
    const times = page.getByLabel('Times');
    await expect(salutation).toHaveValue('Dear reader');
    await salutation.fill('Hey');
    await page.getByLabel('Shout it').check();
    await times.fill('3');
    await page.keyboard.press('ControlOrMeta+s');
    await expect(page.getByText('Draft saved.')).toBeVisible();

    // ...the panel alone makes the post unsaved, and what was saved is there after a reload.
    const save = page.getByRole('button', { name: 'Save', exact: true });
    await expect(save).toBeDisabled();
    await salutation.fill('Good evening');
    await times.fill('');
    await save.click();
    await expect(page.getByText('Post saved.')).toBeVisible();
    await expect(save).toBeDisabled();
    await page.reload();
    await expect(salutation).toHaveValue('Good evening');
    await expect(page.getByLabel('Shout it')).toBeChecked();
    await expect(times).toHaveValue('');

    // The server has the last word on a value the browser lets through...
    await times.fill('9');
    await page.keyboard.press('ControlOrMeta+s');
    await expect(page.getByText('Times must be at most 5.')).toBeVisible();
    await expect(times).toHaveAttribute('aria-invalid', 'true');
    await times.fill('2');
    await page.keyboard.press('ControlOrMeta+s');
    await expect(page.getByText('Times must be at most 5.')).toHaveCount(0);
    await expect(save).toBeDisabled();

    await page.goto('/admin/posts');
    await expect(page.getByRole('columnheader', { name: 'Greeted' })).toBeVisible();
    await page.goto('/admin');
    await expect(page.getByRole('heading', { name: 'Greetings today' })).toBeVisible();
    await page.getByRole('link', { name: 'Open the greetings' }).click();
    await expect(page).toHaveURL(/\/admin\/p\/greeter\/greetings$/);

    await page.goto('/admin/plugins');
    await page.getByRole('button', { name: 'Turn off' }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Turn off' }).click();
    await expect(page.getByText('Greeter is off.')).toBeVisible();
});
