import { expect, test as base } from '@playwright/test';

/**
 * Playwright's `test`, failing any scenario whose pages break the Content Security Policy (Chrome reports each
 * refused script, style or connection in the console) or hit an expression Alpine's CSP build can't evaluate.
 */
export const test = base.extend<{ cspViolations: string[] }>({
    cspViolations: [
        async ({ page }, use) => {
            const violations: string[] = [];
            page.on('console', (message) => {
                const text = message.text();
                if (/Content Security Policy|CSP Parser Error|Alpine Expression Error/i.test(text)) {
                    violations.push(`${page.url()}: ${text}`);
                }
            });
            page.on('pageerror', (error) => {
                if (/CSP|Content Security Policy/i.test(error.message))
                    violations.push(`${page.url()}: ${error.message}`);
            });

            await use(violations);

            expect(violations, 'Content Security Policy violations').toEqual([]);
        },
        { auto: true },
    ],
});

export { expect };
