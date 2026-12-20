import { createHmac } from 'node:crypto';

import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';

/** The seeded author (`database/seeders`); no other scenario signs in as them, so their two-factor sign-in is ours. */
const email = 'author@example.com';
const password = 'password';

/** An authenticator app's code (RFC 6238: SHA-1, 6 digits, 30-second steps) for a base32 key, `steps` steps from now. */
function totp(key: string, steps = 0): string {
    const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';
    let bits = '';
    for (const char of key.replace(/[\s=]/g, '').toUpperCase()) {
        bits += alphabet.indexOf(char).toString(2).padStart(5, '0');
    }
    const secret = Buffer.from(bits.match(/.{8}/g)!.map((byte) => parseInt(byte, 2)));

    const counter = Buffer.alloc(8);
    counter.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 1000 / 30) + steps));

    const hmac = createHmac('sha1', secret).update(counter).digest();
    const offset = hmac[hmac.length - 1] & 0xf;

    return ((hmac.readUInt32BE(offset) & 0x7fffffff) % 1_000_000).toString().padStart(6, '0');
}

async function enterPassword(page: Page) {
    await page.goto('/admin/login');
    await page.getByLabel('Email').fill(email);
    await page.getByLabel('Password').fill(password);
    await page.getByRole('button', { name: 'Sign in' }).click();
}

test('sets up two-factor sign-in and signs in with a code', async ({ page }) => {
    await enterPassword(page);
    await expect(page).toHaveURL(/\/admin$/);

    await page.goto('/admin/profile');
    await page.getByRole('link', { name: 'Set up' }).click();
    await page.getByRole('button', { name: 'Set up two-factor sign-in' }).click();

    await expect(page.getByRole('img', { name: 'QR code for your authenticator app' })).toBeVisible();
    const key = (await page.locator('figcaption code').textContent()) ?? '';

    await page.getByLabel('Code from the app').fill(totp(key));
    await page.getByRole('button', { name: 'Turn on' }).click();
    await expect(page.getByText('Two-factor sign-in is on.')).toBeVisible();
    await expect(page.getByRole('list', { name: 'Recovery codes' }).getByRole('listitem')).toHaveCount(8);

    await page.getByRole('button', { name: 'Sign out' }).click();
    await enterPassword(page);
    await expect(page).toHaveURL(/\/admin\/two-factor-challenge$/);
    await expect(page.getByRole('heading', { name: 'Enter your code' })).toBeVisible();

    // The code that turned it on can't be used again; the app's next one can...
    await page.getByLabel('Code').fill(totp(key, 1));
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page).toHaveURL(/\/admin$/);

    // Leave the author as the seeder made them...
    await page.goto('/admin/profile/two-factor');
    await page.getByLabel('Your password').last().fill(password);
    await page.getByRole('button', { name: 'Turn off two-factor sign-in' }).click();
    await expect(page.getByText('Two-factor sign-in is off.')).toBeVisible();
});
